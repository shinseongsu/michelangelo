import { useEffect, useState } from 'react';
import type { CodeConnection, DesignDoc, DesignNode } from './doc';
import { updateNodes } from './doc';
import { Section } from './fields';
import { collectComponents } from './resolve';
import { transport } from './transport';
import type { Store } from './useDesignDoc';

/**
 * 코드 연결: the code component a main component stands for (package, import, JSX tag, and design property → code
 * prop), and the React code of the selected layer, made by the Rust core (`code` module, MCP `get_code`).
 */

const pascal = (s: string) =>
  s
    .replace(/[^a-zA-Z0-9]+(.)?/g, (_, c: string | undefined) => (c ? c.toUpperCase() : ''))
    .replace(/^./, (c) => c.toUpperCase())
    .replace(/^(\d)/, 'C$1') || 'Component';
const camel = (s: string) => pascal(s).replace(/^./, (c) => c.toLowerCase());

/** A first guess people then correct: each property by its name, the first text property as children. */
export function guessConnection(main: DesignNode): CodeConnection {
  const props: CodeConnection['props'] = {};
  let children = false;
  for (const p of main.props ?? []) {
    const asChildren: boolean = !children && (p.type === 'text' || p.type === 'slot');
    children ||= asChildren;
    props[p.name] = asChildren ? { prop: 'children' } : { prop: camel(p.name) };
  }
  return { package: '', import: pascal(main.name ?? main.id), props };
}

function Input({ label, value, placeholder, onCommit }: { label: string; value: string; placeholder?: string; onCommit: (v: string) => void }) {
  return (
    <input
      key={value}
      className="text-input"
      aria-label={label}
      placeholder={placeholder}
      defaultValue={value}
      onBlur={(e) => e.target.value !== value && onCommit(e.target.value.trim())}
      onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
    />
  );
}

/** Editing a main component's code connection. */
export function CodeSection({ main, store }: { main: DesignNode; store: Store }) {
  const code = main.code;
  const save = (next: CodeConnection | undefined) =>
    store.commit({
      ...store.get(),
      nodes: updateNodes(store.get().nodes, [main.id], (n) => {
        const { code: _old, ...rest } = n;
        return next ? { ...rest, code: next } : rest;
      }),
    });
  const set = (patch: Partial<CodeConnection>) => {
    const next: CodeConnection = { ...code, ...patch };
    for (const k of ['package', 'component'] as const) if (!next[k]) delete next[k];
    save(next);
  };
  const setProp = (name: string, prop: string, map?: Record<string, string>) => {
    const props = { ...code?.props };
    if (!prop) delete props[name];
    else props[name] = { prop, ...(map && Object.keys(map).length && { map }) };
    set({ props });
  };

  return (
    <Section title="코드 연결" action={<CodeButton nodeId={main.id} store={store} />}>
      {!code && (
        <button className="wide-btn" onClick={() => save(guessConnection(main))}>
          코드 컴포넌트 연결
        </button>
      )}
      {code && (
        <div className="code-connect">
          <Input label="패키지" placeholder="패키지 (예: @acme/ui)" value={code.package ?? ''} onCommit={(v) => set({ package: v })} />
          <div className="row">
            <Input label="가져올 이름" placeholder="import" value={code.import ?? ''} onCommit={(v) => set({ import: v })} />
            <Input label="JSX 이름" placeholder={code.import || 'JSX'} value={code.component ?? ''} onCommit={(v) => set({ component: v })} />
          </div>
          {(main.props ?? []).map((p) => {
            const m = code.props?.[p.name];
            return (
              <div key={p.id} className="code-prop">
                <span title={p.type}>{p.name}</span>
                <Input label={`${p.name} 코드 속성`} placeholder="없음" value={m?.prop ?? ''} onCommit={(v) => setProp(p.name, v, m?.map)} />
                {p.type === 'variant' && m && (
                  <div className="code-map">
                    {(p.values ?? []).map((v) => (
                      <Input
                        key={v}
                        label={`${p.name} ${v} 코드 값`}
                        placeholder={v}
                        value={m.map?.[v] ?? ''}
                        onCommit={(to) => {
                          const map = { ...m.map };
                          if (to && to !== v) map[v] = to;
                          else delete map[v];
                          setProp(p.name, m.prop, map);
                        }}
                      />
                    ))}
                  </div>
                )}
              </div>
            );
          })}
          <button className="link" onClick={() => save(undefined)}>
            연결 해제
          </button>
        </div>
      )}
    </Section>
  );
}

/** Only what `get_code` needs: the layer and the main components (and design values) it can use. */
function codeDoc(doc: DesignDoc, nodeId: string, node: DesignNode): DesignDoc {
  const mains = [...collectComponents(doc.nodes).values()].filter((m) => m.id !== nodeId);
  return { version: 2, tokens: doc.tokens, nodes: [node, ...mains] };
}

/** Opens the React code of a layer, with a copy button. */
export function CodeButton({ nodeId, store }: { nodeId: string; store: Store }) {
  const [code, setCode] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  // Scripted screenshots open the code of a layer (MICHELANGELO_OPEN=code:<id>).
  useEffect(() => {
    const onAsk = (e: Event) => (e as CustomEvent<string>).detail === nodeId && void open();
    window.addEventListener('michelangelo:code', onAsk);
    return () => window.removeEventListener('michelangelo:code', onAsk);
  });
  return (
    <>
      <button className="link" title="이 레이어를 React 코드로 보기" onClick={() => void open()}>
        코드 보기
      </button>
      {code !== null && (
        <div className="code-view" role="dialog" aria-label="React 코드">
          <header>
            <strong>React 코드</strong>
            <button
              className="wide-btn"
              onClick={() => {
                void navigator.clipboard.writeText(code).then(() => setCopied(true));
              }}
            >
              {copied ? '복사했어요' : '복사'}
            </button>
            <button className="wide-btn" onClick={() => setCode(null)}>
              닫기
            </button>
          </header>
          <pre>{code}</pre>
        </div>
      )}
    </>
  );

  async function open() {
    setCopied(false);
    const doc = store.get();
    const node = findRaw(doc.nodes, nodeId);
    if (!node) return setCode(`// 레이어 "${nodeId}"을 찾을 수 없어요`);
    try {
      const r = await transport.library<{ code: string }>(codeDoc(doc, nodeId, node), 'code', { id: nodeId });
      setCode(r.code);
    } catch (e) {
      setCode(`// 코드를 만들지 못했어요: ${String(e)}`);
    }
  }
}

function findRaw(nodes: DesignNode[], id: string): DesignNode | undefined {
  for (const n of nodes) {
    if (n.id === id) return n;
    const hit = n.children && findRaw(n.children, id);
    if (hit) return hit;
  }
}
