import { canvasPages, docWarnings, findNode, insertNodes, moveNode, nodesOnPage, parseDoc, removeNodes } from '../src/doc';
import type { DesignDoc, DesignNode } from '../src/doc';
import { exportHtml } from '../src/render';

/**
 * The MCP tools as pure functions: no file system, no protocol. The Rust server (`michelangelo-mcp`)
 * runs this bundle in an embedded JS engine so validation and HTML export stay the editor's own code.
 * It reads design/page.json, calls `runTool`, and writes `write` (and `exportHtml`) back atomically.
 */

export interface ToolContext {
  /** Absolute path of design/page.json, shown by get_outline. */
  designFile: string;
  /** The design format guide (guide/design-guide.md). */
  guide: string;
  /** Absolute path export_html writes to, resolved by the host from `path` against the workspace. */
  exportFile?: string;
}

export interface ToolOutcome {
  text: string;
  isError?: boolean;
  /** New contents of design/page.json, already validated. */
  write?: string;
  /** HTML to write to `ToolContext.exportFile`. */
  exportHtml?: string;
}

type Schema = Record<string, unknown>;
export interface ToolDef {
  name: string;
  title: string;
  description: string;
  inputSchema: Schema;
  annotations?: Record<string, boolean>;
}

const obj = (properties: Record<string, Schema> = {}, required: string[] = []): Schema => ({
  type: 'object',
  properties,
  required,
  additionalProperties: false,
});
const json: Schema = { type: 'object', additionalProperties: {} };
const str: Schema = { type: 'string' };
const index: Schema = { type: 'integer', minimum: 0 };

export const TOOLS: ToolDef[] = [
  {
    name: 'get_guide',
    title: '디자인 파일 형식 안내',
    description: 'Returns the Michelangelo design format guide (layers, stacks, components, variants, breakpoints, interactions). Read it before editing.',
    inputSchema: obj(),
    annotations: { readOnlyHint: true },
  },
  {
    name: 'get_outline',
    title: '레이어 구조 보기',
    description:
      'Lists layers as an indented tree, grouped by canvas page when the document has pages: id, type, name, text, position and size, and tags for components, instances, stacks, and breakpoints. Use it to find ids.',
    inputSchema: obj({ maxDepth: { type: 'integer', minimum: 1, description: 'How many levels to show; default all' } }),
    annotations: { readOnlyHint: true },
  },
  {
    name: 'get_layers',
    title: '레이어 JSON 보기',
    description:
      'Returns the full JSON of the given layers (including children) or of any object with that id, such as a breakpoint or variant. Omit ids for the whole document.',
    inputSchema: obj({ ids: { type: 'array', items: str } }),
    annotations: { readOnlyHint: true },
  },
  {
    name: 'add_layers',
    title: '레이어 추가',
    description:
      'Adds layers (with any children) to a frame, or to the canvas when parentId is null. Layers follow the guide format; missing ids are generated. Returns the new ids.',
    inputSchema: obj(
      {
        parentId: { type: ['string', 'null'], description: 'Frame to add into, or null for a new top-level frame/page' },
        index: { ...index, description: "Position among the parent's children; default last (on top)" },
        layers: { type: 'array', items: json },
      },
      ['parentId', 'layers'],
    ),
  },
  {
    name: 'update_layer',
    title: '레이어 수정',
    description:
      'Changes fields of a layer, or of any object with that id such as a breakpoint or variant. `style` is merged key by key; a null value removes a field or style key.',
    inputSchema: obj({ id: str, changes: json }, ['id', 'changes']),
  },
  {
    name: 'set_override',
    title: '오버라이드 설정',
    description:
      'Sets how one layer looks in a component instance, a breakpoint, or a variant, without changing the shared design. target is the instance, breakpoint, or variant id; layerId is the layer inside it (for a layer inside an instance at a breakpoint, use "<instance id>::<layer id>"). Null values remove that override field; pass reset: true to drop the layer\'s override entirely.',
    inputSchema: obj({ target: str, layerId: str, override: json, reset: { type: 'boolean' } }, ['target', 'layerId']),
  },
  {
    name: 'move_layer',
    title: '레이어 이동',
    description: 'Moves a layer into another frame (or to the canvas with null) at the given index.',
    inputSchema: obj({ id: str, parentId: { type: ['string', 'null'] }, index }, ['id', 'parentId']),
  },
  {
    name: 'delete_layers',
    title: '레이어 삭제',
    description: 'Deletes layers and their children. The open app can undo it with Cmd+Z.',
    inputSchema: obj({ ids: { type: 'array', items: str, minItems: 1 } }, ['ids']),
    annotations: { destructiveHint: true },
  },
  {
    name: 'replace_document',
    title: '문서 전체 교체',
    description: 'Replaces the whole design with a new document ({ "version": 2, "nodes": [...] }). Prefer the smaller tools for edits.',
    inputSchema: obj({ document: json }, ['document']),
    annotations: { destructiveHint: true },
  },
  {
    name: 'validate',
    title: '검사',
    description: 'Checks the design file and lists any problems.',
    inputSchema: obj(),
    annotations: { readOnlyHint: true },
  },
  {
    name: 'export_html',
    title: 'HTML 내보내기',
    description: 'Exports the site (each top-level frame is a page; breakpoints become media queries) to one HTML file and returns its path.',
    inputSchema: obj({ path: { type: 'string', description: 'Output file; default <workspace>/site.html' }, startPage: str }),
  },
];

const ok = (text: string): ToolOutcome => ({ text });
const fail = (text: string): ToolOutcome => ({ text, isError: true });

/** Checks arguments against the small JSON Schema subset the tools use. */
function checkArgs(schema: Schema, value: unknown, at = 'arguments'): string[] {
  const types = ([] as unknown[]).concat(schema.type ?? []) as string[];
  const kind = value === null ? 'null' : Array.isArray(value) ? 'array' : Number.isInteger(value) ? 'integer' : typeof value;
  if (types.length && !types.some((t) => t === kind || (t === 'number' && kind === 'integer'))) return [`${at}: ${types.join(' | ')} 이어야 합니다`];
  const errors: string[] = [];
  if (typeof value === 'number' && typeof schema.minimum === 'number' && value < schema.minimum) errors.push(`${at}: ${schema.minimum} 이상이어야 합니다`);
  if (Array.isArray(value)) {
    if (typeof schema.minItems === 'number' && value.length < schema.minItems) errors.push(`${at}: 항목이 ${schema.minItems}개 이상이어야 합니다`);
    if (schema.items) value.forEach((v, i) => errors.push(...checkArgs(schema.items as Schema, v, `${at}[${i}]`)));
  }
  if (kind === 'object' && schema.properties) {
    const record = value as Record<string, unknown>;
    for (const key of (schema.required as string[]) ?? []) if (!(key in record)) errors.push(`${at}.${key}: 필요합니다`);
    for (const [key, v] of Object.entries(record)) {
      const prop = (schema.properties as Record<string, Schema>)[key];
      if (prop) errors.push(...checkArgs(prop, v, `${at}.${key}`));
      else if (schema.additionalProperties === false) errors.push(`${at}.${key}: 알 수 없는 인자입니다`);
    }
  }
  return errors;
}

const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value));
const randomId = (prefix: string) => `${prefix}-${Math.random().toString(36).slice(2, 10)}`;

/** Gives every layer without an id a fresh one, so agents can send layers without inventing ids. */
function withIds(node: DesignNode): DesignNode {
  return { ...node, id: node.id || randomId(node.type ?? 'layer'), children: node.children?.map(withIds) };
}

/** Merges `changes` into `target`; `null` removes a key, and `style` is merged key by key. */
function merge(target: Record<string, unknown>, changes: Record<string, unknown>) {
  for (const [key, value] of Object.entries(changes)) {
    if (key === 'id') continue;
    if (value === null) delete target[key];
    else if (key === 'style' && typeof value === 'object') {
      const style = { ...(target.style as Record<string, unknown> | undefined) };
      for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
        if (v === null) delete style[k];
        else style[k] = v;
      }
      target.style = style;
    } else target[key] = value;
  }
}

/** Every object in the document with this id: layers, breakpoints, variants, and so on. */
function findById(value: unknown, id: string): Record<string, unknown> | undefined {
  if (Array.isArray(value)) {
    for (const item of value) {
      const hit = findById(item, id);
      if (hit) return hit;
    }
  } else if (value && typeof value === 'object') {
    const record = value as Record<string, unknown>;
    if (record.id === id) return record;
    for (const child of Object.values(record)) {
      const hit = findById(child, id);
      if (hit) return hit;
    }
  }
}

function outline(nodes: DesignNode[], depth: number, maxDepth: number): string[] {
  return nodes.flatMap((n) => {
    const tags = [
      n.component && 'component',
      n.type === 'instance' && `instance of ${n.componentId}`,
      n.layout && `stack ${n.layout.direction}`,
      n.hidden && 'hidden',
      n.breakpoints?.length && `breakpoints: ${n.breakpoints.map((b) => `${b.id} ${b.name} ${b.width}`).join(', ')}`,
    ].filter(Boolean);
    const text = n.type === 'text' && n.text ? ` "${n.text.slice(0, 40)}"` : '';
    const line = `${'  '.repeat(depth)}${n.id}  ${n.type}  ${n.name ?? ''}${text}  (${n.x}, ${n.y}, ${n.width}×${n.height})${tags.length ? `  [${tags.join('; ')}]` : ''}`;
    return depth + 1 < maxDepth && n.children ? [line, ...outline(n.children, depth + 1, maxDepth)] : [line];
  });
}

/** Applies a change to a copy of the design and returns the new file text only if the result is valid. */
function mutate(doc: DesignDoc | undefined, errors: string[], change: (doc: DesignDoc) => string): ToolOutcome {
  if (!doc) return fail(`현재 파일이 올바르지 않아 수정하지 않았습니다:\n${errors.join('\n')}`);
  const next = clone(doc);
  let message: string;
  try {
    message = change(next);
  } catch (e) {
    return fail((e as Error).message);
  }
  const text = `${JSON.stringify(next, null, 2)}\n`;
  const checked = parseDoc(text);
  if (checked.errors.length) return fail(`저장하지 않았습니다. 결과가 올바르지 않습니다:\n${checked.errors.join('\n')}`);
  return { text: withWarnings(message, checked.doc!), write: text };
}

/** Adds what `validate` would warn about, so an agent sees it right after an edit. */
function withWarnings(text: string, doc: DesignDoc): string {
  const warnings = docWarnings(doc);
  return warnings.length ? `${text}\n경고 ${warnings.length}개:\n${warnings.join('\n')}` : text;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any -- arguments are checked against the tool schema first
type Args = Record<string, any>;

/** Runs one MCP tool against the current contents of design/page.json. */
export function runTool(name: string, args: Args | undefined, fileText: string, ctx: ToolContext): ToolOutcome {
  const tool = TOOLS.find((t) => t.name === name);
  if (!tool) return fail(`알 수 없는 도구: ${name}`);
  const a: Args = args ?? {};
  const bad = checkArgs(tool.inputSchema, a);
  if (bad.length) return fail(`잘못된 인자입니다:\n${bad.join('\n')}`);
  if (name === 'get_guide') return ok(ctx.guide);

  const { doc, errors } = parseDoc(fileText);
  switch (name) {
    case 'get_outline':
      if (!doc) return fail(errors.join('\n'));
      if (!doc.pages?.length) return ok(`file: ${ctx.designFile}\n${outline(doc.nodes, 0, a.maxDepth ?? Infinity).join('\n')}`);
      return ok(
        [
          `file: ${ctx.designFile}`,
          ...canvasPages(doc).flatMap((p) => [`# page ${p.id} "${p.name}"`, ...outline(nodesOnPage(doc, p.id), 0, a.maxDepth ?? Infinity)]),
        ].join('\n'),
      );
    case 'get_layers': {
      if (!doc) return fail(errors.join('\n'));
      const ids: string[] | undefined = a.ids;
      if (!ids?.length) return ok(JSON.stringify(doc, null, 2));
      return ok(
        JSON.stringify(
          ids.map((id) => findById(doc, id) ?? { id, error: 'not found' }),
          null,
          2,
        ),
      );
    }
    case 'add_layers': {
      const added = (a.layers as DesignNode[]).map(withIds);
      return mutate(doc, errors, (d) => {
        if (a.parentId && findNode(d.nodes, a.parentId)?.type !== 'frame') throw new Error(`frame "${a.parentId}"을 찾을 수 없습니다`);
        d.nodes = insertNodes(d.nodes, a.parentId, added, a.index);
        return `추가함: ${added.map((n) => n.id).join(', ')}`;
      });
    }
    case 'update_layer':
      return mutate(doc, errors, (d) => {
        const target = findById(d, a.id);
        if (!target) throw new Error(`"${a.id}"을 찾을 수 없습니다`);
        merge(target, a.changes);
        return `수정함: ${a.id}`;
      });
    case 'set_override':
      return mutate(doc, errors, (d) => {
        const owner = findById(d, a.target);
        if (!owner) throw new Error(`"${a.target}"을 찾을 수 없습니다`);
        const overrides = { ...(owner.overrides as Record<string, Record<string, unknown>> | undefined) };
        if (a.reset) delete overrides[a.layerId];
        else {
          const entry = { ...overrides[a.layerId] };
          merge(entry, a.override ?? {});
          overrides[a.layerId] = entry;
        }
        owner.overrides = overrides;
        return `${a.target}의 ${a.layerId} 오버라이드를 ${a.reset ? '초기화' : '설정'}함`;
      });
    case 'move_layer':
      return mutate(doc, errors, (d) => {
        if (!findNode(d.nodes, a.id)) throw new Error(`레이어 "${a.id}"을 찾을 수 없습니다`);
        const siblings = a.parentId ? findNode(d.nodes, a.parentId)?.children : d.nodes;
        if (!siblings) throw new Error(`frame "${a.parentId}"을 찾을 수 없습니다`);
        d.nodes = moveNode(d.nodes, a.id, a.parentId, a.index ?? siblings.filter((n) => n.id !== a.id).length);
        return `이동함: ${a.id}`;
      });
    case 'delete_layers':
      return mutate(doc, errors, (d) => {
        const ids: string[] = a.ids;
        const missing = ids.filter((id) => !findNode(d.nodes, id));
        if (missing.length) throw new Error(`찾을 수 없는 레이어: ${missing.join(', ')}`);
        d.nodes = removeNodes(d.nodes, ids);
        return `삭제함: ${ids.join(', ')}`;
      });
    case 'replace_document':
      return mutate(doc, errors, (d) => {
        Object.assign(d, a.document);
        return '문서를 교체함';
      });
    case 'validate':
      return errors.length ? fail(errors.join('\n')) : ok(withWarnings('문제 없음', doc!));
    case 'export_html':
      if (!doc) return fail(errors.join('\n'));
      if (!ctx.exportFile) return fail('내보낼 경로가 없습니다');
      return { text: `내보냄: ${ctx.exportFile}`, exportHtml: exportHtml(doc, a.startPage) };
  }
  return fail(`알 수 없는 도구: ${name}`);
}
