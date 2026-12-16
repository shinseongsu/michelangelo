import { useEffect, useState } from 'react';
import type { CodeConnection, DesignDoc, DesignNode } from './doc';
import { updateNodes } from './doc';
import { Section } from './fields';
import { collectComponents } from './resolve';
import { transport } from './transport';
import type { CodeAsk, CodeTarget } from './CodeView';
import { CodeView } from './CodeView';
import type { Store } from './useDesignDoc';

/**
 * 코드 연결: the code component a main component stands for (package, import, JSX tag, design property → code
 * prop, and its source file), checking it against the props in that source, bringing new props over from the
 * code, and the code of the selected layer (React, Vue, Svelte, or HTML), all made by the Rust core (`code`).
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

interface Finding {
  kind: string;
  prop: string;
  message: string;
}

interface CheckResult {
  source: string;
  code: { component: string; props: { name: string; type: string; required: boolean }[]; open: string[] };
  problems: Finding[];
  notes: Finding[];
}

/** 코드와 맞춰 보기: the main's props against its source; problems first, then what the design does not cover. */
function CodeCheck({ result, onClose }: { result: CheckResult; onClose: () => void }) {
  return (
    <div className="code-check" role="region" aria-label="코드와 맞춰 본 결과">
      <header>
        <strong>
          {result.problems.length ? `맞지 않는 곳 ${result.problems.length}개` : '코드와 맞아요'}
          {result.notes.length > 0 && ` · 참고 ${result.notes.length}개`}
        </strong>
        <button className="link" onClick={onClose}>
          닫기
        </button>
      </header>
      <p className="code-check-source">
        {result.code.component} · 속성 {result.code.props.length}개 · {result.source}
      </p>
      <ul>
        {result.problems.map((f, i) => (
          <li key={`p${i}`} className="problem">
            {f.message}
          </li>
        ))}
        {result.notes.map((f, i) => (
          <li key={`n${i}`} className="note">
            {f.message}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Editing a main component's code connection. */
export function CodeSection({ main, store }: { main: DesignNode; store: Store }) {
  const code = main.code;
  const [check, setCheck] = useState<CheckResult | null>(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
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
    for (const k of ['package', 'component', 'source'] as const) if (!next[k]) delete next[k];
    save(next);
  };
  const setProp = (name: string, prop: string, map?: Record<string, unknown>) => {
    const props = { ...code?.props };
    if (!prop) delete props[name];
    else props[name] = { prop, ...(map && Object.keys(map).length && { map }) };
    set({ props });
  };

  /** The source named by the connection, or one the person picks (which is then kept as the source). */
  const source = async () => {
    if (code?.source && transport.readSource) return transport.readSource(code.source);
    const picked = transport.pickSource ? await transport.pickSource() : null;
    if (picked) set({ source: picked.path });
    return picked;
  };
  const run = async (what: 'check' | 'import') => {
    setBusy(true);
    setMessage('');
    try {
      const file = await source();
      if (!file) return;
      if (what === 'check') {
        setCheck(await transport.library<CheckResult>(store.get(), 'code_check', { id: main.id, text: file.text, path: file.path }));
      } else {
        const r = await transport.library<{ doc: DesignDoc; message: string }>(store.get(), 'code_import', {
          nodeId: main.id,
          text: file.text,
          path: file.path,
        });
        store.commit(r.doc);
        setMessage(r.message);
      }
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };
  // Scripted screenshots check a main against its source (MICHELANGELO_OPEN=codecheck:<id>).
  useEffect(() => {
    const onAsk = (e: Event) => (e as CustomEvent<string>).detail === main.id && void run('check');
    window.addEventListener('michelangelo:codecheck', onAsk);
    return () => window.removeEventListener('michelangelo:codecheck', onAsk);
  });

  return (
    <Section title="코드 연결" action={<CodeButton nodeId={main.id} store={store} isMain />}>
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
          <Input label="소스 파일" placeholder="소스 파일 (예: src/Button.tsx)" value={code.source ?? ''} onCommit={(v) => set({ source: v })} />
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
                        value={m.map?.[v] === undefined ? '' : String(m.map[v])}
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
          {transport.readSource && (
            <div className="row code-actions">
              <button className="wide-btn" disabled={busy} title="소스 파일의 props와 이 컴포넌트의 속성·값을 비교해요" onClick={() => void run('check')}>
                코드와 맞춰 보기
              </button>
              <button
                className="wide-btn"
                disabled={busy}
                title="코드에만 있는 props와 값을 이 컴포넌트에 더해요. 지우지는 않아요"
                onClick={() => void run('import')}
              >
                코드에서 더하기
              </button>
            </div>
          )}
          {message && <p className="text-check-note">{message}</p>}
          {check && <CodeCheck result={check} onClose={() => setCheck(null)} />}
          <button className="link" onClick={() => save(undefined)}>
            연결 해제
          </button>
        </div>
      )}
    </Section>
  );
}

/** Only what `get_code` needs: the layer, the main components, and the design values with their modes. */
function codeDoc(doc: DesignDoc, nodeId: string, node: DesignNode): DesignDoc {
  const mains = [...collectComponents(doc.nodes).values()].filter((m) => m.id !== nodeId);
  return { ...doc, nodes: [node, ...mains] };
}

/** Opens the code of a layer. */
export function CodeButton({ nodeId, store, isMain = false }: { nodeId: string; store: Store; isMain?: boolean }) {
  const [open, setOpen] = useState<{ doc: DesignDoc; initial?: Partial<CodeAsk> } | null>(null);
  const show = (initial?: Partial<CodeAsk>) => {
    const doc = store.get();
    const node = findRaw(doc.nodes, nodeId);
    if (node) setOpen({ doc: codeDoc(doc, nodeId, node), initial });
  };
  // Scripted screenshots open the code of a layer (MICHELANGELO_OPEN=code:<id>[:<zoom>[:<framework>[:component|css]]]).
  useEffect(() => {
    const onAsk = (e: Event) => {
      const [id, target, option] = (e as CustomEvent<string>).detail.split('|');
      if (id !== nodeId) return;
      show({ ...(target && { target: target as CodeTarget }), component: option === 'component', css: option === 'css' });
    };
    window.addEventListener('michelangelo:code', onAsk);
    return () => window.removeEventListener('michelangelo:code', onAsk);
  });
  return (
    <>
      <button className="link" title="이 레이어를 React·Vue·Svelte·HTML 코드로 보기" onClick={() => show()}>
        코드 보기
      </button>
      {open && <CodeView doc={open.doc} nodeId={nodeId} isMain={isMain} initial={open.initial} onClose={() => setOpen(null)} />}
    </>
  );
}

function findRaw(nodes: DesignNode[], id: string): DesignNode | undefined {
  for (const n of nodes) {
    if (n.id === id) return n;
    const hit = n.children && findRaw(n.children, id);
    if (hit) return hit;
  }
}
