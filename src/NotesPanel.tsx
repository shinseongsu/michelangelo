import { useMemo, useState } from 'react';
import './system.css';
import type { DesignDoc } from './doc';
import { findNode } from './doc';
import { Icon } from './Icons';
import { addNote, contextLabel, deleteNote, layerPages, notePage, notesOf, reopenNote, replyNote, resolveNote, when } from './notes';
import type { Note } from './notes';

const AUTHOR_KEY = 'michelangelo.noteAuthor';

function savedAuthor(): string {
  try {
    return localStorage.getItem(AUTHOR_KEY) ?? '';
  } catch {
    return '';
  }
}

/** The number a note shows on its pin: `note-<n>`'s n, else its place in the list. */
export const pinNumber = (note: Note, index: number) => note.id.match(/^note-(\d+)$/)?.[1] ?? String(index + 1);

interface Props {
  doc: DesignDoc;
  /** The one selected layer, if any; a new note goes on it. */
  selectedId: string | null;
  /** The breakpoint or variant being edited; a note on a layer is about the layer there. */
  context: string | null;
  currentPage: string;
  /** Canvas point in the middle of the screen, for a note on an empty spot. */
  center: () => { x: number; y: number };
  focusId: string | null;
  onCommit: (doc: DesignDoc) => void;
  onReveal: (note: Note) => void;
  onClose: () => void;
}

/** 메모 panel: review notes people leave, answer, and agents close (MCP get_notes, reply_note, resolve_note). */
export function NotesPanel({ doc, selectedId, context, currentPage, center, focusId, onCommit, onReveal, onClose }: Props) {
  const [tab, setTab] = useState<'open' | 'resolved'>('open');
  const [draft, setDraft] = useState('');
  const [author, setAuthor] = useState(savedAuthor);
  const [closing, setClosing] = useState<{ id: string; reply: string; close: boolean } | null>(null);
  const notes = notesOf(doc);
  const tops = useMemo(() => layerPages(doc), [doc]);
  const open = notes.filter((n) => !n.resolved);
  const shown = (tab === 'open' ? open : notes.filter((n) => n.resolved)).slice().reverse();
  const target = selectedId ? findNode(doc.nodes, selectedId.split('::').pop()!) : undefined;
  const pageNames = new Map((doc.pages ?? []).map((p) => [p.id, p.name]));

  const keepAuthor = (name: string) => {
    setAuthor(name);
    try {
      localStorage.setItem(AUTHOR_KEY, name);
    } catch {
      // Private windows have no storage; the name is kept for this session.
    }
  };

  const leave = () => {
    if (!draft.trim()) return;
    const spot = center();
    const { doc: next } = selectedId
      ? addNote(doc, { layer: selectedId, text: draft, author, context })
      : addNote(doc, { layer: '', text: draft, author, page: currentPage, ...spot });
    onCommit(next);
    setDraft('');
    setTab('open');
  };

  const layerLabel = (n: Note) => {
    if (!n.layer) return '캔버스';
    const layer = findNode(doc.nodes, n.layer.split('::').pop()!);
    return layer ? (layer.name ?? layer.id) : `${n.layer} (지워짐)`;
  };

  return (
    <div className="text-check notes-panel" role="dialog" aria-label="메모">
      <header>
        <h3>메모</h3>
        <button className="icon-btn" aria-label="메모 닫기" onClick={onClose}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <div className="note-compose">
        <textarea
          rows={2}
          placeholder={
            target
              ? `'${target.name ?? target.id}'${context && contextLabel(doc, context) ? ` (${contextLabel(doc, context)})` : ''}에 남길 메모`
              : '캔버스 가운데에 남길 메모'
          }
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) leave();
          }}
        />
        <div className="note-compose-row">
          <input aria-label="작성자" placeholder="이름" value={author} onChange={(e) => keepAuthor(e.target.value)} />
          <button className="primary" disabled={!draft.trim()} onClick={leave}>
            남기기
          </button>
        </div>
      </div>
      <div className="segmented check-tabs notes-tabs" role="tablist" aria-label="메모 상태">
        <button role="tab" aria-selected={tab === 'open'} className={tab === 'open' ? 'active' : ''} onClick={() => setTab('open')}>
          열림 {open.length}
        </button>
        <button role="tab" aria-selected={tab === 'resolved'} className={tab === 'resolved' ? 'active' : ''} onClick={() => setTab('resolved')}>
          닫힘 {notes.length - open.length}
        </button>
      </div>
      {!shown.length && <p className="text-check-note">{tab === 'open' ? '열린 메모가 없어요' : '닫힌 메모가 없어요'}</p>}
      <ul className="text-check-list">
        {shown.map((n) => {
          const page = notePage(doc, n, tops);
          return (
            <li key={n.id} className={`note-item ${focusId === n.id ? 'focus' : ''}`}>
              <button onClick={() => onReveal(n)}>
                <span className="text-check-meta">
                  <b className={`note-pin-num ${n.resolved ? 'done' : ''}`}>{pinNumber(n, notes.indexOf(n))}</b> {n.author} · {when(n.date)} · {layerLabel(n)}
                  {n.context ? ` · ${contextLabel(doc, n.context) ?? `${n.context} (지워짐)`}` : ''}
                  {page !== currentPage && pageNames.get(page) ? ` · ${pageNames.get(page)}` : ''}
                </span>
                <span className="text-check-message">{n.text}</span>
                {n.replies?.map((r, i) => (
                  <span key={i} className="note-reply">
                    <b>{r.author}</b> {r.text}
                  </span>
                ))}
              </button>
              {closing?.id === n.id ? (
                <div className="note-close-row">
                  <input
                    autoFocus
                    aria-label={closing.close ? '고친 내용' : '답글'}
                    placeholder={closing.close ? '고친 내용 한 줄 (안 써도 돼요)' : '답글'}
                    value={closing.reply}
                    onChange={(e) => setClosing({ ...closing, reply: e.target.value })}
                    onKeyDown={(e) => {
                      if (e.key === 'Escape') setClosing(null);
                    }}
                  />
                  <button
                    className="primary"
                    disabled={!closing.close && !closing.reply.trim()}
                    onClick={() => {
                      onCommit(closing.close ? resolveNote(doc, n.id, author, closing.reply) : replyNote(doc, n.id, author, closing.reply));
                      setClosing(null);
                    }}
                  >
                    {closing.close ? '닫기' : '답글'}
                  </button>
                </div>
              ) : (
                <div className="note-actions">
                  <button onClick={() => setClosing({ id: n.id, reply: '', close: false })}>답글</button>
                  {n.resolved ? (
                    <>
                      <button onClick={() => onCommit(reopenNote(doc, n.id))}>다시 열기</button>
                      <button onClick={() => onCommit(deleteNote(doc, n.id))}>지우기</button>
                    </>
                  ) : (
                    <button onClick={() => setClosing({ id: n.id, reply: '', close: true })}>처리했어요</button>
                  )}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
