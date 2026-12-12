import { hoverTarget, reachableStates, removeVariant, setGrid, shownVariant, slotOf } from './components';
import { findNode, findPath, newId, parentOf, removeNodes, replaceNode, updateNodes } from './doc';
import type { Breakpoint, ComponentVariant, DesignDoc, DesignNode, Layout, NodeOverride, VariantValues } from './doc';

export { addVariant, removeVariant, VARIANT_PRESETS } from './components';

/**
 * Instance layers are shown with ids "<instance id>::<layer id>". Edits to them, and edits made
 * while a breakpoint or variant is active, are stored as overrides instead of changing the shared design.
 */
export const SEP = '::';
export const isComposite = (id: string) => id.includes(SEP);
export const BREAKPOINT_GAP = 100;
/** Spacing of a component set: the main and its variants side by side inside a dashed box. */
export const SET_PAD = 40;
export const SET_GAP = 40;

const BP_KEYS = ['x', 'y', 'width', 'height', 'widthMode', 'heightMode', 'hidden', 'style', 'layout'] as const;
const INSTANCE_KEYS = [...BP_KEYS, 'text', 'src'] as const;
/** Interactions and effects are the same in every breakpoint and variant. */
const MOTION_FIELDS = [
  'link',
  'hover',
  'press',
  'appear',
  'loop',
  'scrollTransform',
  'scrollSpeed',
  'ticker',
  'textEffect',
  'position',
  'pin',
  'scrollSection',
  'overlay',
  'pageTransition',
  'interactions',
  'transition',
] as const;
const SHARED_KEYS = ['text', 'src', 'media', 'name', 'locked', ...MOTION_FIELDS] as const;
// A variant may change content too, so only these stay the same in every variant.
const VARIANT_SHARED_KEYS = ['name', 'locked', 'media', ...MOTION_FIELDS] as const;
/** What an instance takes from its main unless it sets its own. */
const INHERITED = [
  'link',
  'hover',
  'press',
  'appear',
  'loop',
  'scrollTransform',
  'scrollSpeed',
  'ticker',
  'position',
  'pin',
  'scrollSection',
  'transition',
] as const;
type Key = (typeof INSTANCE_KEYS)[number] | (typeof SHARED_KEYS)[number];
type Diff = Record<string, unknown>;

export const DEFAULT_LAYOUT: Layout = { direction: 'column', gap: 16, padding: 16, align: 'start', justify: 'start' };

export const BREAKPOINT_PRESETS = [
  { name: 'Tablet', width: 810 },
  { name: 'Phone', width: 390 },
];

export function applyOverride(node: DesignNode, o?: NodeOverride): DesignNode {
  if (!o) return node;
  // A swap or nested variant choice is applied before the nested instance is expanded; see liftStructural.
  const { style, layout, componentId: _swap, values: _values, ...rest } = o;
  const next: DesignNode = { ...node, ...rest };
  if (style) {
    const merged = { ...node.style };
    for (const [key, value] of Object.entries(style)) {
      if (value === null) delete merged[key];
      else merged[key] = value;
    }
    next.style = merged;
  }
  if (layout === null) delete next.layout;
  else if (layout) next.layout = layout;
  return next;
}

function diff(a: DesignNode, b: DesignNode, keys: readonly Key[]): Diff {
  const out: Diff = {};
  for (const key of keys) {
    if (key === 'style') {
      const style: Record<string, string | number | null> = {};
      for (const k of new Set([...Object.keys(a.style ?? {}), ...Object.keys(b.style ?? {})])) {
        if (a.style?.[k] !== b.style?.[k]) style[k] = b.style?.[k] ?? null;
      }
      if (Object.keys(style).length) out.style = style;
    } else if (key === 'layout') {
      if (JSON.stringify(a.layout) !== JSON.stringify(b.layout)) out.layout = b.layout ?? null;
    } else if (JSON.stringify(a[key]) !== JSON.stringify(b[key])) {
      out[key] = b[key];
    }
  }
  return out;
}

function merge(existing: NodeOverride | undefined, d: Diff): NodeOverride {
  const out = { ...existing, ...d } as NodeOverride;
  if (existing?.style || d.style) out.style = { ...existing?.style, ...(d.style as NodeOverride['style']) };
  return out;
}

const componentLists = new WeakMap<DesignNode[], Map<string, DesignNode>>();

/**
 * Every main component by id. Cached per layer list: large files have tens of thousands of layers, and this
 * is asked for on every render. Edits make a new list, so the cache never goes stale. Callers only read the map.
 */
export function collectComponents(nodes: DesignNode[]): Map<string, DesignNode> {
  const hit = componentLists.get(nodes);
  if (hit) return hit;
  const into = new Map<string, DesignNode>();
  const walk = (list: DesignNode[]) => {
    for (const node of list) {
      if (node.component) into.set(node.id, node);
      if (node.children) walk(node.children);
    }
  };
  walk(nodes);
  componentLists.set(nodes, into);
  return into;
}

/**
 * Instance swaps and nested variant choices change which layers a nested instance has, so they are moved onto the
 * nested instance nodes of the main before it is expanded. Keys "<nested>::<layer>" are handed down to that nested instance.
 */
function liftStructural(layers: DesignNode[], ...sources: Record<string, NodeOverride>[]): DesignNode[] {
  return layers.map((layer) => {
    if (layer.type === 'frame') return layer.children ? { ...layer, children: liftStructural(layer.children, ...sources) } : layer;
    if (layer.type !== 'instance') return layer;
    let next = layer;
    for (const source of sources) {
      for (const [key, o] of Object.entries(source)) {
        if (o.componentId === undefined && o.values === undefined) continue;
        if (key === layer.id) {
          if (o.componentId !== undefined && o.componentId !== next.componentId)
            next = { ...next, componentId: o.componentId, values: undefined, variant: undefined };
          if (o.values) next = { ...next, values: { ...next.values, ...o.values }, variant: undefined };
        } else if (key.startsWith(`${layer.id}${SEP}`)) {
          const inner = key.slice(layer.id.length + SEP.length);
          const own = next.overrides?.[inner];
          const lifted: NodeOverride = { ...own };
          if (o.componentId !== undefined) lifted.componentId = o.componentId;
          if (o.values) lifted.values = { ...own?.values, ...o.values } as VariantValues;
          next = { ...next, overrides: { ...next.overrides, [inner]: lifted } };
        }
      }
    }
    return next;
  });
}

/** Replaces each instance with a frame that holds a copy of its main component's layers. */
/**
 * Expansion is cached per layer object. Edits keep unchanged layers as the same objects, so after an edit
 * only the changed path is expanded again, and the cached results keep their identity for React. An
 * instance also depends on every main component, so the cache is dropped whenever any main changes.
 */
const expandCache = new WeakMap<DesignNode, { version: number; stack: string; result: DesignNode }>();
const expandedLists = new WeakMap<DesignNode[], { version: number; result: DesignNode[] }>();
let mainsVersion = 0;
let lastMains: DesignNode[] = [];

function versionOf(components: Map<string, DesignNode>): number {
  const mains = [...components.values()];
  if (mains.length !== lastMains.length || mains.some((m, i) => m !== lastMains[i])) {
    lastMains = mains;
    mainsVersion += 1;
  }
  return mainsVersion;
}

export function expand(nodes: DesignNode[], components = collectComponents(nodes)): DesignNode[] {
  const version = versionOf(components);
  const whole = expandedLists.get(nodes);
  if (whole?.version === version) return whole.result;

  const go = (list: DesignNode[], stack: string[]): DesignNode[] => {
    const key = stack.join('>');
    let changed = false;
    const out = list.map((node) => {
      const hit = expandCache.get(node);
      const result = hit && hit.version === version && hit.stack === key ? hit.result : expandOne(node, stack);
      if (result !== hit?.result) expandCache.set(node, { version, stack: key, result });
      if (result !== node) changed = true;
      return result;
    });
    return changed ? out : list;
  };

  const expandOne = (node: DesignNode, stack: string[]): DesignNode => {
    if (node.type !== 'instance') {
      if (!node.children) return node;
      const children = go(node.children, stack);
      return children === node.children ? node : { ...node, children };
    }
    const main = node.componentId ? components.get(node.componentId) : undefined;
    if (!main || stack.includes(main.id)) {
      return {
        ...ownOf(node),
        type: 'frame',
        name: node.name ?? 'Missing component',
        instanceOf: node.componentId ?? '',
        style: { background: '#ff3b6b22', border: '1px dashed #ff3b6b' },
        children: [],
      };
    }
    const variantId = shownVariant(main, node);
    const shown = instanceView(node, main, variantId, stack);
    const hoverId = hoverTarget(main, node);
    const out = !hoverId || hoverId === variantId ? shown : { ...shown, hoverState: instanceView(node, main, hoverId, stack) };
    const reach = reachableStates(main, node);
    if (!reach) return out;
    const views = reach.states.map((s, i) => (i === 0 ? shown : instanceView(node, main, s ?? undefined, stack)));
    return { ...out, machine: { views, moves: reach.moves } };
  };

  /** The instance as it looks in one variant: main, then that variant's changes, then the instance's own. */
  const instanceView = (node: DesignNode, main: DesignNode, variantId: string | undefined, stack: string[]): DesignNode => {
    const variant = main.variants?.find((v) => v.id === variantId)?.overrides ?? {};
    const overrides = node.overrides ?? {};
    const root = applyOverride(main, variant[main.id]);
    const inner = [...stack, main.id];
    // Slot content is the instance's own layers, so it keeps its ids and is edited like any other layer.
    const slots = new Map<string, DesignNode[]>();
    for (const child of node.children ?? []) {
      const slot = slotOf(main, child);
      if (slot) slots.set(slot, [...(slots.get(slot) ?? []), child]);
    }
    const prefix = (layer: DesignNode): DesignNode => {
      const o = applyOverride(applyOverride(layer, variant[layer.id]), overrides[layer.id]);
      const content = slots.get(layer.id);
      return {
        ...o,
        id: `${node.id}${SEP}${layer.id}`,
        component: undefined,
        expose: undefined,
        children: content ? go(content, inner) : o.children?.map(prefix),
        hoverState: o.hoverState && prefix(o.hoverState),
        machine: o.machine && { ...o.machine, views: o.machine.views.map(prefix) },
      };
    };
    return {
      ...root,
      ...ownOf(node),
      type: 'frame',
      name: node.name ?? main.name,
      component: undefined,
      breakpoints: undefined,
      variants: undefined,
      props: undefined,
      values: undefined,
      description: undefined,
      hoverVariant: undefined,
      interactions: undefined,
      instanceOf: main.id,
      style: { ...root.style, ...node.style },
      layout: node.layout ?? root.layout,
      ...Object.fromEntries(INHERITED.map((k) => [k, node[k] ?? root[k]])),
      children: go(liftStructural(root.children ?? [], variant, overrides), inner).map(prefix),
    };
  };
  const result = go(nodes, []);
  expandedLists.set(nodes, { version, result });
  return result;
}

/** What an instance root takes from itself rather than from its main. */
const ownOf = (node: DesignNode) => ({
  id: node.id,
  x: node.x,
  y: node.y,
  width: node.width,
  height: node.height,
  widthMode: node.widthMode,
  heightMode: node.heightMode,
  hidden: node.hidden,
  locked: node.locked,
  slot: node.slot,
});

/** Applies overrides by layer id; layers without one stay the same objects. */
function applyOverridesDeep(node: DesignNode, overrides: Record<string, NodeOverride>): DesignNode {
  const o = applyOverride(node, overrides[node.id]);
  if (!o.children) return o;
  const children = o.children.map((c) => applyOverridesDeep(c, overrides));
  return children.every((c, i) => c === o.children![i]) ? o : { ...o, children };
}

/** Caches a derived view per pair of source objects, so an unchanged page or main keeps its view object. */
function memo2<A extends object, B extends object, R>(fn: (a: A, b: B) => R): (a: A, b: B) => R {
  const cache = new WeakMap<A, WeakMap<B, R>>();
  return (a, b) => {
    let inner = cache.get(a);
    if (!inner) cache.set(a, (inner = new WeakMap()));
    if (!inner.has(b)) inner.set(b, fn(a, b));
    return inner.get(b)!;
  };
}

/** A page as it looks at one breakpoint. */
export const breakpointView = memo2((page: DesignNode, bp: Breakpoint): DesignNode => ({
  ...applyOverridesDeep(page, bp.overrides ?? {}),
  width: bp.width,
  widthMode: 'fixed',
}));
/** A main component (already expanded) as it looks in one of its variants. */
export const variantView = memo2((main: DesignNode, variant: ComponentVariant): DesignNode => applyOverridesDeep(main, variant.overrides ?? {}));

/**
 * Where edits go while a breakpoint or variant is active. `owner` is the page or main component
 * whose layers the context changes; layers elsewhere are edited in the shared design.
 */
export type EditContext = { kind: 'breakpoint'; owner: DesignNode; entry: Breakpoint } | { kind: 'variant'; owner: DesignNode; entry: ComponentVariant };

export function findContext(nodes: DesignNode[], id: string | null): EditContext | undefined {
  if (!id) return;
  for (const page of nodes) {
    const bp = page.breakpoints?.find((b) => b.id === id);
    if (bp) return { kind: 'breakpoint', owner: page, entry: bp };
  }
  for (const main of collectComponents(nodes).values()) {
    const v = main.variants?.find((x) => x.id === id);
    if (v) return { kind: 'variant', owner: main, entry: v };
  }
}

/** Whether a layer of the resolved view belongs to the context's page or main component. */
const inContext = (view: DesignNode[], c: EditContext, id: string) => Boolean(findPath(view, id)?.some((n) => n.id === c.owner.id));

export function isInContext(doc: DesignDoc, ctxId: string | null, id: string): boolean {
  const c = findContext(doc.nodes, ctxId);
  return Boolean(c && inContext(expand(doc.nodes), c, id));
}

/** Writes a context's changed entry back into its page's breakpoints or its main's variants. */
function storeContext(nodes: DesignNode[], c: EditContext, entry: Breakpoint | ComponentVariant): DesignNode[] {
  return updateNodes(nodes, [c.owner.id], (n) =>
    c.kind === 'breakpoint'
      ? { ...n, breakpoints: n.breakpoints!.map((b) => (b.id === entry.id ? (entry as Breakpoint) : b)) }
      : { ...n, variants: n.variants!.map((v) => (v.id === entry.id ? entry : v)) },
  );
}

export const pageOfBreakpoint = (nodes: DesignNode[], bpId: string) => nodes.find((n) => n.breakpoints?.some((b) => b.id === bpId));

/** Canvas x of a page's breakpoint frame, which sits to the right of the page. */
export function breakpointX(page: DesignNode, index: number): number {
  let x = page.x + page.width + BREAKPOINT_GAP;
  for (let i = 0; i < index; i++) x += page.breakpoints![i].width + BREAKPOINT_GAP;
  return x;
}

/** Right edge of a top-level node with its breakpoint frames or variant frames; variants are estimated at the main's width. */
export function pageRight(page: DesignNode): number {
  if (page.component && page.props?.some((p) => p.type === 'variant')) {
    const cols = Math.max(...[...setGrid(page).values()].map((c) => c.col)) + 1;
    return page.x + (page.width + SET_GAP) * cols - SET_GAP + SET_PAD;
  }
  const count = page.breakpoints?.length ?? 0;
  return count ? breakpointX(page, count - 1) + page.breakpoints![count - 1].width : page.x + page.width;
}

/** The design as shown in a breakpoint or variant, or the shared design when `ctxId` is null. */
const viewCache = new WeakMap<DesignNode[], { expanded: DesignNode[]; byContext: Map<string | null, DesignNode[]> }>();

export function resolveView(doc: DesignDoc, ctxId: string | null): DesignNode[] {
  const expanded = expand(doc.nodes);
  let entry = viewCache.get(doc.nodes);
  if (!entry || entry.expanded !== expanded) viewCache.set(doc.nodes, (entry = { expanded, byContext: new Map() }));
  if (!entry.byContext.has(ctxId)) entry.byContext.set(ctxId, resolveContext(doc, expanded, ctxId));
  return entry.byContext.get(ctxId)!;
}

function resolveContext(doc: DesignDoc, view: DesignNode[], ctxId: string | null): DesignNode[] {
  const c = findContext(doc.nodes, ctxId);
  if (!c) return view;
  if (c.kind === 'variant') return updateNodes(view, [c.owner.id], (main) => variantView(main, c.entry));
  return view.map((page) => (page.id === c.owner.id ? breakpointView(page, c.entry) : page));
}

/**
 * Applies `fn` to each node as the editor shows it, and stores the result where it belongs:
 * the node itself, its instance's overrides, or the active breakpoint's or variant's overrides.
 */
export function editNodes(doc: DesignDoc, ids: string[], fn: (n: DesignNode) => DesignNode, ctxId: string | null): DesignDoc {
  const base = expand(doc.nodes);
  let nodes = doc.nodes;
  const c = findContext(doc.nodes, ctxId);
  const entry = c ? { ...c.entry, overrides: { ...c.entry.overrides } } : undefined;
  const isVariant = c?.kind === 'variant';

  const editShared = (id: string, before: DesignNode, change: (n: DesignNode) => DesignNode) => {
    if (!isComposite(id)) {
      nodes = updateNodes(nodes, [id], change);
      return;
    }
    const [instanceId, ...rest] = id.split(SEP);
    const layerId = rest.join(SEP);
    const d = diff(before, change(before), INSTANCE_KEYS);
    if (!Object.keys(d).length) return;
    nodes = updateNodes(nodes, [instanceId], (inst) => ({ ...inst, overrides: { ...inst.overrides, [layerId]: merge(inst.overrides?.[layerId], d) } }));
  };

  for (const id of ids) {
    const before = findNode(base, id);
    if (!before) continue;
    if (c && entry && inContext(base, c, id)) {
      const isRoot = id === c.owner.id;
      const shown = applyOverride(before, entry.overrides[id]);
      const current = isRoot && c.kind === 'breakpoint' ? { ...shown, width: (entry as Breakpoint).width } : shown;
      const after = fn(current);
      const d = diff(current, after, isVariant ? INSTANCE_KEYS : BP_KEYS);
      if (isRoot) {
        // Breakpoint and variant frames are placed next to their page or main, never moved on their own.
        delete d.x;
        delete d.y;
        if (c.kind === 'breakpoint') {
          (entry as Breakpoint).width = Math.max(1, Math.round(after.width));
          delete d.width;
          delete d.widthMode;
        }
      }
      if (Object.keys(d).length) entry.overrides[id] = merge(entry.overrides[id], d);
      // Content such as text is the same at every breakpoint; names and interactions in every variant.
      const shared = diff(current, after, isVariant ? VARIANT_SHARED_KEYS : SHARED_KEYS);
      if (Object.keys(shared).length) editShared(id, before, (n) => ({ ...n, ...(shared as Partial<DesignNode>) }));
    } else {
      editShared(id, before, fn);
    }
  }
  if (c && entry) nodes = storeContext(nodes, c, entry);
  return { ...doc, nodes };
}

/**
 * Deletes shared layers, and hides layers that belong to an instance or the active context.
 * Deleting a variant frame's root removes that variant.
 */
export function deleteNodes(doc: DesignDoc, ids: string[], ctxId: string | null): DesignDoc {
  const base = expand(doc.nodes);
  const c = findContext(doc.nodes, ctxId);
  if (c?.kind === 'variant' && ids.includes(c.owner.id)) return removeVariant(doc, c.owner.id, c.entry.id);
  // Deleting a breakpoint frame removes that breakpoint, as in Framer, never the page behind it.
  if (c?.kind === 'breakpoint' && ids.includes(c.owner.id)) {
    return { ...doc, nodes: updateNodes(doc.nodes, [c.owner.id], (p) => ({ ...p, breakpoints: p.breakpoints!.filter((b) => b.id !== c.entry.id) })) };
  }
  const soft = ids.filter((id) => isComposite(id) || (c && inContext(base, c, id) && id !== c.owner.id));
  const hard = ids.filter((id) => !soft.includes(id));
  const hidden = editNodes(doc, soft, (n) => ({ ...n, hidden: true }), ctxId);
  return { ...hidden, nodes: removeNodes(hidden.nodes, hard) };
}

/** Where the selected layer's override lives, if it has one. */
export function overrideOf(doc: DesignDoc, id: string, ctxId: string | null): NodeOverride | undefined {
  const c = findContext(doc.nodes, ctxId);
  if (c && inContext(expand(doc.nodes), c, id)) return c.entry.overrides?.[id];
  if (isComposite(id)) {
    const [instanceId, ...rest] = id.split(SEP);
    return findNode(doc.nodes, instanceId)?.overrides?.[rest.join(SEP)];
  }
}

export function resetOverride(doc: DesignDoc, id: string, ctxId: string | null): DesignDoc {
  const drop = (map: Record<string, NodeOverride> | undefined, key: string) => {
    const next = { ...map };
    delete next[key];
    return next;
  };
  const c = findContext(doc.nodes, ctxId);
  if (c && inContext(expand(doc.nodes), c, id)) {
    return { ...doc, nodes: storeContext(doc.nodes, c, { ...c.entry, overrides: drop(c.entry.overrides, id) }) };
  }
  if (isComposite(id)) {
    const [instanceId, ...rest] = id.split(SEP);
    return { ...doc, nodes: updateNodes(doc.nodes, [instanceId], (n) => ({ ...n, overrides: drop(n.overrides, rest.join(SEP)) })) };
  }
  return doc;
}

/** Turns a layer into a main component, wrapping it in a frame when it is not one. */
export function createComponent(doc: DesignDoc, id: string): { doc: DesignDoc; id: string } {
  const node = findNode(doc.nodes, id);
  if (!node || node.type === 'instance' || node.component) return { doc, id };
  if (node.type === 'frame') {
    return { doc: { ...doc, nodes: updateNodes(doc.nodes, [id], (n) => ({ ...n, component: true })) }, id };
  }
  const wrapper: DesignNode = {
    id: newId('component'),
    type: 'frame',
    name: node.name ?? 'Component',
    component: true,
    x: node.x,
    y: node.y,
    width: node.width,
    height: node.height,
    widthMode: 'hug',
    heightMode: 'hug',
    layout: { ...DEFAULT_LAYOUT, gap: 0, padding: 0 },
    children: [{ ...node, x: 0, y: 0 }],
  };
  return { doc: { ...doc, nodes: replaceNode(doc.nodes, id, wrapper) }, id: wrapper.id };
}

export function makeInstance(main: DesignNode, x: number, y: number, values?: VariantValues): DesignNode {
  return {
    id: newId('instance'),
    type: 'instance',
    componentId: main.id,
    name: main.name,
    x,
    y,
    width: main.width,
    height: main.height,
    widthMode: main.widthMode,
    heightMode: main.heightMode,
    ...(values && Object.keys(values).length && { values }),
  };
}

/** Replaces an instance with an ordinary copy of what it shows, in the variant it shows. */
export function detachInstance(doc: DesignDoc, id: string): { doc: DesignDoc; id: string } {
  const resolved = findNode(expand(doc.nodes), id);
  if (!resolved?.instanceOf || (!parentOf(doc.nodes, id) && !doc.nodes.some((n) => n.id === id))) return { doc, id };
  const renamed = new Map<string, string>();
  // The copy shows mains that may sit on another canvas page; only a top-level instance keeps its own `page`.
  const ownPage = doc.nodes.find((n) => n.id === id)?.page;
  const strip = (n: DesignNode, root = false): DesignNode => {
    const { instanceOf: _drop, hoverState: _hover, machine: _machine, slot: _slot, transition: _transition, interactions: _ix, page: _page, ...rest } = n;
    const next = newId(n.type);
    renamed.set(n.id, next);
    return { ...rest, ...(root && ownPage !== undefined && { page: ownPage }), id: next, children: n.children?.map((c) => strip(c)) };
  };
  const real = strip(resolved, true);
  // Breakpoint overrides keyed "<instance>::<layer>" follow the layers to their new ids.
  const rekey = (overrides: Record<string, NodeOverride> | undefined) =>
    overrides && Object.fromEntries(Object.entries(overrides).map(([key, value]) => [renamed.get(key) ?? key, value]));
  const nodes = replaceNode(doc.nodes, id, real).map((page) =>
    page.breakpoints ? { ...page, breakpoints: page.breakpoints.map((b) => ({ ...b, overrides: rekey(b.overrides) })) } : page,
  );
  return { doc: { ...doc, nodes }, id: real.id };
}
