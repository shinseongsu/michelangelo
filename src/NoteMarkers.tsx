import { useLayoutEffect, useMemo, useState } from 'react';
import type { Viewport } from './Canvas';
import type { DesignDoc } from './doc';
import { layerPages, notePage, notesOf } from './notes';
import type { Note } from './notes';
import { pinNumber } from './NotesPanel';

interface Props {
  doc: DesignDoc;
  viewport: Viewport;
  currentPage: string;
  onPick: (note: Note) => void;
}

/**
 * Pins for open notes over the canvas. A note on a layer sits at the layer's top-right corner as the
 * canvas draws it (so it follows instances, breakpoints, and stacks; a note about a breakpoint or
 * variant sits on that view); a note on a spot sits at its
 * canvas point. Layers that are not drawn (another page, or off screen) have no pin.
 */
export function NoteMarkers({ doc, viewport, currentPage, onPick }: Props) {
  const notes = notesOf(doc);
  const tops = useMemo(() => layerPages(doc), [doc]);
  const open = useMemo(
    () => notes.map((n, i) => ({ n, i })).filter(({ n }) => !n.resolved && notePage(doc, n, tops) === currentPage),
    [notes, doc, tops, currentPage],
  );
  const [spots, setSpots] = useState<{ note: Note; label: string; x: number; y: number }[]>([]);

  useLayoutEffect(() => {
    if (!open.length) {
      setSpots((s) => (s.length ? [] : s));
      return;
    }
    // Wait a frame so the canvas has drawn the layers at this zoom.
    const frame = requestAnimationFrame(() => {
      const stage = document.querySelector<HTMLElement>('.stage');
      if (!stage) return;
      const box = stage.getBoundingClientRect();
      const next: typeof spots = [];
      for (const { n, i } of open) {
        if (n.layer) {
          // A note about a breakpoint or variant sits on the layer as that view draws it.
          const inView = n.context
            ? stage.querySelector<HTMLElement>(`[data-bp-root="${CSS.escape(n.context)}"] [data-node-id="${CSS.escape(n.layer)}"]`)
            : null;
          const el = inView ?? stage.querySelector<HTMLElement>(`[data-node-id="${CSS.escape(n.layer)}"]`);
          if (!el) continue;
          const r = el.getBoundingClientRect();
          next.push({ note: n, label: pinNumber(n, i), x: r.right - box.left, y: r.top - box.top });
        } else {
          next.push({ note: n, label: pinNumber(n, i), x: (n.x ?? 0) * viewport.zoom + viewport.x, y: (n.y ?? 0) * viewport.zoom + viewport.y });
        }
      }
      setSpots(next);
    });
    return () => cancelAnimationFrame(frame);
  }, [open, viewport]);

  if (!spots.length) return null;
  return (
    <div className="note-markers" aria-label="메모 표시">
      {spots.map((s) => (
        <button
          key={s.note.id}
          className="note-marker"
          style={{ left: s.x, top: s.y }}
          title={`${s.note.author}: ${s.note.text}`}
          onClick={() => onPick(s.note)}
        >
          {s.label}
        </button>
      ))}
    </div>
  );
}
