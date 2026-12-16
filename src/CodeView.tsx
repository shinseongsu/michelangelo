import { useEffect, useState } from 'react';
import type { DesignDoc } from './doc';
import type { CodeFile } from './transport';
import { transport } from './transport';

/**
 * 코드 보기: a layer as React, Vue, Svelte, or HTML, made by the Rust core (`code` module, MCP `get_code`).
 * React with inline styles is one file; every other form is files with CSS classes, media queries for
 * breakpoints, and hover, press, and variant interactions. A main component can be written as its own
 * component (props, variants, states).
 */

export type CodeTarget = 'react' | 'vue' | 'svelte' | 'html';

const TARGETS: { id: CodeTarget; label: string }[] = [
  { id: 'react', label: 'React' },
  { id: 'vue', label: 'Vue' },
  { id: 'svelte', label: 'Svelte' },
  { id: 'html', label: 'HTML' },
];

export interface CodeAsk {
  target: CodeTarget;
  css: boolean;
  component: boolean;
}

interface Props {
  doc: DesignDoc;
  nodeId: string;
  /** The layer is a main component, so it can be written as a component of its own. */
  isMain: boolean;
  initial?: Partial<CodeAsk>;
  onClose: () => void;
}

export function CodeView({ doc, nodeId, isMain, initial, onClose }: Props) {
  const [ask, setAsk] = useState<CodeAsk>({ target: 'react', css: false, component: false, ...initial });
  const [files, setFiles] = useState<CodeFile[] | null>(null);
  const [error, setError] = useState('');
  const [shown, setShown] = useState(0);
  const [notice, setNotice] = useState('');

  useEffect(() => {
    let live = true;
    setError('');
    setNotice('');
    transport
      .library<{ files: CodeFile[] }>(doc, 'code', {
        id: nodeId,
        target: ask.target,
        styles: ask.css || ask.target !== 'react' ? 'css' : 'inline',
        component: ask.component,
      })
      .then((r) => {
        if (!live) return;
        setFiles(r.files);
        setShown(0);
      })
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [doc, nodeId, ask]);

  const file = files?.[Math.min(shown, files.length - 1)];
  const set = (patch: Partial<CodeAsk>) => setAsk((a) => ({ ...a, ...patch }));
  const copy = (text: string, what: string) => void navigator.clipboard.writeText(text).then(() => setNotice(`${what} 복사했어요`));
  const save = async () => {
    if (!files || !transport.saveCodeFiles) return;
    try {
      const folder = await transport.saveCodeFiles(files);
      if (folder) setNotice(`파일 ${files.length}개를 저장했어요`);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="code-view" role="dialog" aria-label="코드 보기">
      <header>
        <strong>코드 보기</strong>
        <div className="code-targets" role="tablist" aria-label="프레임워크">
          {TARGETS.map((t) => (
            <button
              key={t.id}
              role="tab"
              aria-selected={ask.target === t.id}
              className={ask.target === t.id ? 'active' : ''}
              onClick={() => set({ target: t.id })}
            >
              {t.label}
            </button>
          ))}
        </div>
        {ask.target === 'react' && !ask.component && (
          <label className="code-option">
            <input type="checkbox" checked={ask.css} onChange={(e) => set({ css: e.target.checked })} />
            CSS 클래스로
          </label>
        )}
        {isMain && (
          <label className="code-option" title="속성은 props, 변형은 data 속성, Pressed·Hover 같은 상태는 :active·:hover로 씁니다">
            <input type="checkbox" checked={ask.component} onChange={(e) => set({ component: e.target.checked })} />
            컴포넌트로
          </label>
        )}
        <span className="code-notice" role="status">
          {notice}
        </span>
        <button className="wide-btn" disabled={!files} onClick={() => file && copy(file.text, files && files.length > 1 ? `${file.path}을` : '코드를')}>
          복사
        </button>
        {transport.saveCodeFiles && (
          <button className="wide-btn" disabled={!files} onClick={() => void save()}>
            파일로 저장
          </button>
        )}
        <button className="wide-btn" onClick={onClose}>
          닫기
        </button>
      </header>
      {files && files.length > 1 && (
        <nav className="code-files" aria-label="파일">
          {files.map((f, i) => (
            <button key={f.path} className={i === shown ? 'active' : ''} onClick={() => setShown(i)}>
              {f.path}
            </button>
          ))}
        </nav>
      )}
      {error ? <p className="code-error">코드를 만들지 못했어요: {error}</p> : <pre>{file?.text ?? '만드는 중…'}</pre>}
    </div>
  );
}
