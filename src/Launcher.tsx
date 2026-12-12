import { useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import { workspace } from './workspace';
import type { RecentWorkspace, TemplateId } from './workspace';

/** The start screen, as in PowerPoint: start something new, or pick up a design opened before. */

const TEMPLATES: { id: TemplateId; title: string; detail: string; preview: ReactNode }[] = [
  {
    id: 'blank-web',
    title: '빈 웹 페이지',
    detail: '1280 × 800',
    preview: <div className="tpl-sheet tpl-web" />,
  },
  {
    id: 'blank-mobile',
    title: '빈 모바일 화면',
    detail: '360 × 720',
    preview: <div className="tpl-sheet tpl-mobile" />,
  },
  {
    id: 'sample',
    title: '예제 사이트',
    detail: '컴포넌트·인터랙션 예제',
    preview: (
      <div className="tpl-sheet tpl-web tpl-sample">
        <i className="tpl-nav" />
        <i className="tpl-hero" />
        <i className="tpl-line" />
        <i className="tpl-line short" />
        <span className="tpl-cards">
          <i />
          <i />
          <i />
        </span>
      </div>
    ),
  },
];

const HUES = [210, 262, 330, 20, 42, 150, 186];

function hue(name: string) {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return HUES[h % HUES.length];
}

function ago(ms: number) {
  const diff = Date.now() - ms;
  const min = Math.floor(diff / 60000);
  if (min < 1) return '방금';
  if (min < 60) return `${min}분 전`;
  const hours = Math.floor(min / 60);
  if (hours < 24) return `${hours}시간 전`;
  const days = Math.floor(hours / 24);
  if (days === 1) return '어제';
  if (days < 7) return `${days}일 전`;
  const d = new Date(ms);
  return `${d.getFullYear()}. ${d.getMonth() + 1}. ${d.getDate()}.`;
}

function bytes(n?: number | null) {
  if (n == null) return '';
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${(n / 1024 / 1024).toFixed(n < 10 * 1024 * 1024 ? 1 : 0)} MB`;
}

export function Launcher() {
  const [recents, setRecents] = useState<RecentWorkspace[] | null>(null);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [renaming, setRenaming] = useState<{ path: string; name: string } | null>(null);

  const refresh = () =>
    workspace
      .recents()
      .then(setRecents)
      .catch((e) => {
        setRecents([]);
        setError(String(e));
      });

  useEffect(() => {
    void refresh();
    // Coming back to the window (for example after a folder moved) shows the list as it is now.
    const onFocus = () => void refresh();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, []);

  const run = async (key: string, step: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(key);
    setError('');
    try {
      await step();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (recents ?? []).filter((r) => !q || r.name.toLowerCase().includes(q) || r.path.toLowerCase().includes(q));
  }, [recents, query]);

  const saveName = async () => {
    if (!renaming) return;
    const { path, name } = renaming;
    setRenaming(null);
    await workspace.rename(path, name).catch((e) => setError(String(e)));
    void refresh();
  };

  return (
    <div className="launcher">
      <header className="launcher-top">
        <span className="launcher-brand">Michelangelo</span>
      </header>
      <main className="launcher-body">
        <section>
          <h1 className="launcher-heading">새로 만들기</h1>
          <div className="tpl-row">
            {TEMPLATES.map((t) => (
              <button key={t.id} className="tpl" disabled={!!busy} onClick={() => run(t.id, () => workspace.create(t.id))}>
                <span className="tpl-preview">{t.preview}</span>
                <span className="tpl-title">{busy === t.id ? '만드는 중…' : t.title}</span>
                <span className="tpl-detail">{t.detail}</span>
              </button>
            ))}
            <button className="tpl" disabled={!!busy} onClick={() => run('choose', () => workspace.choose())}>
              <span className="tpl-preview tpl-open">
                <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" aria-hidden="true">
                  <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.2l2 2h8.8A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z" />
                </svg>
              </span>
              <span className="tpl-title">{busy === 'choose' ? '여는 중…' : '폴더 열기…'}</span>
              <span className="tpl-detail">design/page.json 이 있는 폴더</span>
            </button>
          </div>
        </section>

        {error && (
          <div className="launcher-error" role="alert">
            {error}
          </div>
        )}

        <section className="recent">
          <div className="recent-head">
            <h2 className="launcher-heading">최근 항목</h2>
            {!!recents?.length && (
              <input className="recent-search" placeholder="검색" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="최근 항목 검색" />
            )}
          </div>
          {recents && !recents.length && (
            <p className="recent-empty">아직 연 디자인이 없어요. 위에서 새로 만들거나 폴더를 열어 보세요. 한 번 연 디자인은 여기에 남아요.</p>
          )}
          {recents && !!recents.length && !shown.length && <p className="recent-empty">‘{query}’와 맞는 항목이 없어요.</p>}
          <ul className="recent-grid">
            {shown.map((r) => {
              const editing = renaming?.path === r.path;
              const h = hue(r.name);
              return (
                <li key={r.path} className={`rcard ${r.exists ? '' : 'missing'}`}>
                  <button
                    className="rcard-open"
                    disabled={!!busy || editing}
                    onClick={() =>
                      r.exists
                        ? run(r.path, () => workspace.open(r.path))
                        : setError(`‘${r.name}’ 폴더를 찾을 수 없어요. 옮겼다면 폴더 열기로 다시 열어 주세요.`)
                    }
                    title={r.path}
                  >
                    <span
                      className="rcard-thumb"
                      style={r.thumbnail ? undefined : { background: `linear-gradient(135deg, hsl(${h} 65% 55%), hsl(${h + 35} 70% 38%))` }}
                    >
                      {r.thumbnail ? (
                        <>
                          <img className="rcard-cover" src={r.thumbnail} alt="" draggable={false} />
                        </>
                      ) : (
                        <span className="rcard-initial">{[...r.name.trim()][0]?.toUpperCase() ?? '?'}</span>
                      )}
                      {busy === r.path && <span className="rcard-busy">여는 중…</span>}
                      {!r.exists && <span className="rcard-busy">찾을 수 없음</span>}
                    </span>
                    {editing ? (
                      <input
                        className="recent-rename"
                        autoFocus
                        value={renaming.name}
                        onClick={(e) => e.stopPropagation()}
                        onChange={(e) => setRenaming({ path: r.path, name: e.target.value })}
                        onBlur={saveName}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') void saveName();
                          if (e.key === 'Escape') setRenaming(null);
                        }}
                      />
                    ) : (
                      <span className="rcard-name">{r.name}</span>
                    )}
                    <span className="rcard-meta">
                      {ago(r.openedAt)}에 열어 봄{r.exists && r.size ? ` · ${bytes(r.size)}` : ''}
                    </span>
                  </button>
                  <span className="rcard-actions">
                    <button title="이름 바꾸기" aria-label="이름 바꾸기" onClick={() => setRenaming({ path: r.path, name: r.name })}>
                      <svg
                        width="13"
                        height="13"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        aria-hidden="true"
                      >
                        <path d="M4 20h4L19 9l-4-4L4 16z" />
                      </svg>
                    </button>
                    {r.exists && (
                      <button title="Finder에서 보기" aria-label="Finder에서 보기" onClick={() => workspace.reveal(r.path).catch((e) => setError(String(e)))}>
                        <svg
                          width="13"
                          height="13"
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="2"
                          strokeLinejoin="round"
                          aria-hidden="true"
                        >
                          <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.2l2 2h8.8A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z" />
                        </svg>
                      </button>
                    )}
                    <button
                      title="목록에서 지우기 (폴더는 그대로 남아요)"
                      aria-label="목록에서 지우기"
                      onClick={() =>
                        workspace
                          .forget(r.path)
                          .then(refresh)
                          .catch((e) => setError(String(e)))
                      }
                    >
                      <svg
                        width="13"
                        height="13"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2"
                        strokeLinecap="round"
                        aria-hidden="true"
                      >
                        <path d="M6 6l12 12M18 6L6 18" />
                      </svg>
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </section>
      </main>
    </div>
  );
}
