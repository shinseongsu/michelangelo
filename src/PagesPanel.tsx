import { useState } from 'react';
import { canvasPages, nodesOnPage, pageOf } from './doc';
import type { CanvasPage, DesignDoc } from './doc';
import { Icon } from './Icons';
import type { Store } from './useDesignDoc';

interface Props {
  doc: DesignDoc;
  store: Store;
  current: string;
  setCurrent: (id: string) => void;
  /** Top-level layers selected on the current page, which the move button sends to another page. */
  selectedTop: string[];
}

/** Gives a document without `pages` an explicit first page, so every top-level node can name its page. */
function withPages(doc: DesignDoc): { doc: DesignDoc; pages: CanvasPage[] } {
  if (doc.pages?.length) return { doc, pages: doc.pages };
  const first: CanvasPage = { id: 'page-1', name: '페이지 1' };
  return { doc: { ...doc, pages: [first], nodes: doc.nodes.map((n) => ({ ...n, page: first.id })) }, pages: [first] };
}

const nextPageId = (pages: CanvasPage[]) => {
  let i = pages.length + 1;
  while (pages.some((p) => p.id === `page-${i}`)) i++;
  return `page-${i}`;
};

/** Figma-style pages list above the layers: switch, add, rename, delete, and move selected layers between pages. */
export function PagesPanel({ doc, store, current, setCurrent, selectedTop }: Props) {
  const [renaming, setRenaming] = useState<string | null>(null);
  const [open, setOpen] = useState(true);
  const pages = canvasPages(doc);

  const addPage = () => {
    const base = withPages(store.get());
    const page: CanvasPage = { id: nextPageId(base.pages), name: `페이지 ${base.pages.length + 1}` };
    store.commit({ ...base.doc, pages: [...base.pages, page] });
    setCurrent(page.id);
    setRenaming(page.id);
  };

  const rename = (id: string, name: string) => {
    setRenaming(null);
    const trimmed = name.trim();
    if (!trimmed) return;
    const base = withPages(store.get());
    const target = id === '' ? base.pages[0].id : id;
    store.commit({ ...base.doc, pages: base.pages.map((p) => (p.id === target ? { ...p, name: trimmed } : p)) });
    if (id === '') setCurrent(target);
  };

  /** Deletes the page and the layers on it, as Figma does. Cmd+Z brings both back. */
  const remove = (id: string) => {
    const latest = store.get();
    if (canvasPages(latest).length < 2) return;
    const gone = new Set(nodesOnPage(latest, id).map((n) => n.id));
    const rest = latest.pages!.filter((p) => p.id !== id);
    store.commit({ ...latest, pages: rest, nodes: latest.nodes.filter((n) => !gone.has(n.id)) });
    if (current === id) setCurrent(rest[0].id);
  };

  const moveSelection = (to: string) => {
    const base = withPages(store.get());
    const ids = new Set(selectedTop);
    store.commit({ ...base.doc, nodes: base.doc.nodes.map((n) => (ids.has(n.id) ? { ...n, page: to } : n)) });
  };

  const counts = new Map<string, number>();
  for (const n of doc.nodes) counts.set(pageOf(doc, n), (counts.get(pageOf(doc, n)) ?? 0) + 1);

  return (
    <div className="pages">
      <div className="pages-head">
        <button className={`caret ${open ? 'open' : ''}`} aria-label="페이지 목록 펼치기" onClick={() => setOpen(!open)}>
          <Icon name="caret" size={10} />
        </button>
        <span className="pages-title">페이지</span>
        <button className="icon-btn" aria-label="페이지 추가" title="페이지 추가" onClick={addPage}>
          <Icon name="plus" size={13} />
        </button>
      </div>
      {open &&
        pages.map((p) => (
          <div
            key={p.id || 'implicit'}
            className={`page-row ${p.id === current ? 'active' : ''}`}
            onClick={() => setCurrent(p.id)}
            onDoubleClick={() => setRenaming(p.id)}
          >
            <span className="page-check">{p.id === current ? '✓' : ''}</span>
            {renaming === p.id ? (
              <input
                autoFocus
                className="rename"
                defaultValue={p.name}
                onClick={(e) => e.stopPropagation()}
                onBlur={(e) => rename(p.id, e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') e.currentTarget.blur();
                  if (e.key === 'Escape') setRenaming(null);
                }}
              />
            ) : (
              <span className="page-name">{p.name}</span>
            )}
            <span className="page-count">{counts.get(p.id) ?? 0}</span>
            <span className="layer-actions">
              {p.id !== current && selectedTop.length > 0 && (
                <button
                  aria-label="선택한 레이어를 이 페이지로 옮기기"
                  title={`선택한 레이어 ${selectedTop.length}개를 이 페이지로 옮기기`}
                  onClick={(e) => {
                    e.stopPropagation();
                    moveSelection(p.id);
                  }}
                >
                  <Icon name="arrowRight" size={12} />
                </button>
              )}
              {pages.length > 1 && (
                <button
                  aria-label="페이지 삭제"
                  title="페이지와 그 안의 레이어 삭제 (⌘Z로 되돌리기)"
                  onClick={(e) => {
                    e.stopPropagation();
                    remove(p.id);
                  }}
                >
                  <Icon name="close" size={11} />
                </button>
              )}
            </span>
          </div>
        ))}
    </div>
  );
}
