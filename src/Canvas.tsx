import { Fragment, memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, PointerEvent as ReactPointerEvent, ReactNode } from 'react';
import { findNode, findPath, insertNodes, moveNode, newId, parentOf } from './doc';
import type { ReviewState } from './review';
import type { DesignDoc, DesignNode, NodeType } from './doc';
import { nodeElement } from './dom';
import { canvasMoved } from './canvasActivity';
import { nodeCss } from './render';
import { viewportVariables } from './tokens';
import { paddingOf } from './layout';
import { isMedia } from './media';
import { MediaPlayer } from './MediaPlayer';
import { addVariant, isComponentSet, setGrid, variantLabel } from './components';
import { breakpointView, breakpointX, deleteNodes, editNodes, expand, isComposite, resolveView, SET_GAP, SET_PAD, variantView } from './resolve';
import type { Store } from './useDesignDoc';

export type Tool = 'move' | 'hand' | Exclude<NodeType, 'instance'>;
export interface Viewport {
  x: number;
  y: number;
  zoom: number;
}
interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
interface Guide {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}
interface FrameLabel {
  id: string;
  bp: string | null;
  name: string;
  component: boolean;
  rect: Rect;
}
interface SetBox {
  id: string;
  name: string;
  count: number;
  rect: Rect;
}
interface Overlay {
  selected: Rect[];
  hover: Rect | null;
  tops: FrameLabel[];
  sets: SetBox[];
}
interface Hit {
  path: string[];
  bp: string | null;
}

const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as const;
type Handle = (typeof HANDLES)[number];
const DRAW_TOOLS: Tool[] = ['frame', 'rectangle', 'ellipse', 'text', 'image', 'video', 'lottie', 'rive'];
const MIN_SIZE = 1;
const SNAP_PX = 6;
const SET_LABEL_ROOM = 20;

interface NodeViewProps {
  node: DesignNode;
  parent?: DesignNode;
  editingId: string | null;
  onEditDone: (id: string, text: string) => void;
}

/**
 * Edits keep unchanged layers as the same objects, so a layer re-renders only when it, its parent (whose
 * layout decides its CSS), or the text being edited changes. This keeps large files responsive.
 */
const NodeView = memo(
  function NodeView({ node, parent, editingId, onEditDone }: NodeViewProps) {
    return (
      <div data-node-id={node.id} style={nodeCss(node, parent) as CSSProperties}>
        {node.type === 'text' && (node.id === editingId ? <TextEditor node={node} onDone={onEditDone} /> : node.text)}
        {node.type === 'image' && <img src={node.src} alt={node.name ?? ''} draggable={false} className="fill" />}
        {isMedia(node.type) && <MediaPlayer node={node} />}
        {node.children?.map((child) => (
          <NodeView key={child.id} node={child} parent={node} editingId={editingId} onEditDone={onEditDone} />
        ))}
      </div>
    );
  },
  (a, b) =>
    a.node === b.node &&
    a.parent === b.parent &&
    a.onEditDone === b.onEditDone &&
    (a.editingId === b.editingId || (!containsId(a.node, a.editingId) && !containsId(a.node, b.editingId))),
);

/** A viewport-width collection's values for a frame of this width, as CSS variables (none without such a collection). */
function viewportStyle(doc: DesignDoc, width: number): CSSProperties | undefined {
  const vars = viewportVariables(doc, width);
  return Object.keys(vars).length ? (vars as CSSProperties) : undefined;
}

/** Wraps a top-level frame in its viewport-width values; without a viewport-width collection it adds nothing to the page. */
function ViewportVars({ doc, width, children }: { doc: DesignDoc; width: number; children: ReactNode }) {
  const style = viewportStyle(doc, width);
  return style ? <div style={style}>{children}</div> : <>{children}</>;
}

/** Whether the text being edited is inside this layer, so only that branch re-renders when editing starts or stops. */
function containsId(node: DesignNode, id: string | null): boolean {
  if (!id) return false;
  return node.id === id || Boolean(node.children?.some((c) => containsId(c, id)));
}

/** One stable positioned copy per derived view object, so memoized layers below it are not re-rendered. */
const positioned = new WeakMap<DesignNode, Map<number, DesignNode>>();
function atX(node: DesignNode, x: number): DesignNode {
  let byX = positioned.get(node);
  if (!byX) positioned.set(node, (byX = new Map()));
  if (!byX.has(x)) byX.set(x, { ...node, x });
  return byX.get(x)!;
}
const setItems = new WeakMap<DesignNode, DesignNode>();

/** Lays the main and its variants out in a row; a top-level frame cannot fill anything there. */
const SET_PARENT: DesignNode = {
  id: '',
  type: 'frame',
  x: 0,
  y: 0,
  width: 0,
  height: 0,
  layout: { direction: 'row', gap: 0, padding: 0, align: 'start', justify: 'start' },
};
const asSetItem = (n: DesignNode): DesignNode => {
  if (!setItems.has(n))
    setItems.set(n, { ...n, widthMode: n.widthMode === 'fill' ? 'fixed' : n.widthMode, heightMode: n.heightMode === 'fill' ? 'fixed' : n.heightMode });
  return setItems.get(n)!;
};

/** A component set, as in Figma: the main and each variant in a grid, columns by the first property's values and rows by the others'. */
function VariantSet({
  main,
  context,
  editingId,
  onEditDone,
}: {
  main: DesignNode;
  context: string | null;
  editingId: string | null;
  onEditDone: (id: string, text: string) => void;
}) {
  const grid = setGrid(main);
  const cell = (id: string | null) => ({ gridColumn: grid.get(id)!.col + 1, gridRow: grid.get(id)!.row + 1 });
  return (
    <div
      data-variant-set={main.id}
      className="variant-set"
      style={{ left: main.x - SET_PAD, top: main.y - SET_PAD, padding: SET_PAD, gap: SET_GAP, display: main.hidden ? 'none' : undefined }}
    >
      <div style={cell(null)}>
        <NodeView node={asSetItem(main)} parent={SET_PARENT} editingId={context === null ? editingId : null} onEditDone={onEditDone} />
      </div>
      {(main.variants ?? []).map((v) => (
        <div key={v.id} data-bp-root={v.id} style={cell(v.id)}>
          <NodeView node={asSetItem(variantView(main, v))} parent={SET_PARENT} editingId={context === v.id ? editingId : null} onEditDone={onEditDone} />
        </div>
      ))}
    </div>
  );
}

function TextEditor({ node, onDone }: { node: DesignNode; onDone: (id: string, text: string) => void }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    window.getSelection()?.selectAllChildren(el);
  }, []);
  return (
    <span
      ref={ref}
      className="text-editing"
      contentEditable="plaintext-only"
      suppressContentEditableWarning
      onPointerDown={(e) => e.stopPropagation()}
      onBlur={(e) => onDone(node.id, e.currentTarget.innerText)}
      onKeyDown={(e) => {
        if (e.key === 'Escape') e.currentTarget.blur();
      }}
    >
      {node.text}
    </span>
  );
}

const union = (rects: Rect[]): Rect => {
  const x = Math.min(...rects.map((r) => r.x));
  const y = Math.min(...rects.map((r) => r.y));
  return { x, y, width: Math.max(...rects.map((r) => r.x + r.width)) - x, height: Math.max(...rects.map((r) => r.y + r.height)) - y };
};

/** A click starts at the top level's direct children and stays at the selection's level afterwards. */
function pick(path: string[], selection: string[], deep: boolean, view: DesignNode[]): string {
  if (deep) return path[path.length - 1];
  const current = selection[0];
  if (current) {
    const i = path.indexOf(current);
    if (i > 0) return current;
    const parentId = parentOf(view, current)?.id;
    const j = parentId ? path.indexOf(parentId) : -1;
    if (j >= 0 && j + 1 < path.length) return path[j + 1];
  }
  return path[Math.min(1, path.length - 1)];
}

function defaultNode(type: Tool, rect: Rect, topLevel: boolean, count: number): DesignNode {
  const base = { id: newId(type), x: Math.round(rect.x), y: Math.round(rect.y), width: Math.round(rect.width), height: Math.round(rect.height) };
  switch (type) {
    case 'frame':
      return { ...base, type, name: `Frame ${count}`, style: topLevel ? { background: '#ffffff' } : {}, children: [] };
    case 'text':
      return { ...base, type, name: 'Text', text: 'Text', widthMode: 'hug', heightMode: 'hug', style: { color: '#000000', fontSize: 16, fontFamily: 'Inter' } };
    case 'image':
      return { ...base, type, name: 'Image', src: 'https://picsum.photos/800/600' };
    case 'video':
      return { ...base, type, name: 'Video', src: '' };
    case 'lottie':
      return { ...base, type, name: 'Lottie', src: '' };
    case 'rive':
      return { ...base, type, name: 'Rive', src: '' };
    case 'ellipse':
      return { ...base, type, name: 'Ellipse', style: { background: '#d9d9d9' } };
    default:
      return { ...base, type: 'rectangle', name: 'Rectangle', style: { background: '#d9d9d9' } };
  }
}

interface Props {
  doc: DesignDoc;
  store: Store;
  selection: string[];
  setSelection: (ids: string[]) => void;
  context: string | null;
  setContext: (bp: string | null) => void;
  tool: Tool;
  setTool: (tool: Tool) => void;
  hoverId: string | null;
  setHoverId: (id: string | null) => void;
  viewport: Viewport;
  setViewport: (update: (v: Viewport) => Viewport) => void;
  /** The component set whose label was clicked, as opposed to its default variant. */
  pickedSet: string | null;
  setPickedSet: (id: string | null) => void;
  /** Top-level node ids on the current canvas page; the canvas draws only these. */
  visible: Set<string>;
  /**
   * Draws top-level frames far outside the window as empty boxes of the same size. Off while something reads
   * every layer from the canvas DOM (문구 점검, motion export).
   */
  cull?: boolean;
  /** Reviewed top-level frames: `ready` (검토 완료) or `changed` (변경됨) since. */
  review?: Map<string, ReviewState>;
}

/**
 * Stands in for a top-level layer far outside the window: same id and box, so labels, snapping, and marquee
 * selection still find it, but none of its layers are in the DOM.
 */
const Placeholder = memo(function Placeholder({ node, size }: { node: DesignNode; size?: { width: number; height: number } }) {
  return (
    <div
      data-node-id={node.id}
      data-culled=""
      style={{
        display: node.hidden ? 'none' : undefined,
        position: 'absolute',
        left: node.x,
        top: node.y,
        width: size?.width ?? node.width,
        height: size?.height ?? node.height,
        background: (node.style?.background as string | undefined) ?? 'transparent',
        borderRadius: node.style?.borderRadius as number | undefined,
      }}
    />
  );
});

/** Top-level layers within this many window sizes of the window are drawn in full. */
const CULL_MARGIN = 1;

export function Canvas({
  doc,
  store,
  selection,
  setSelection,
  context,
  setContext,
  tool,
  setTool,
  hoverId,
  setHoverId,
  viewport,
  setViewport,
  pickedSet,
  setPickedSet,
  visible,
  cull = true,
  review,
}: Props) {
  const stageRef = useRef<HTMLDivElement>(null);
  const worldRef = useRef<HTMLDivElement>(null);
  const vp = useRef(viewport);
  vp.current = viewport;
  // Updated synchronously so a gesture measures in the breakpoint it started in.
  const ctx = useRef(context);
  ctx.current = context;
  const spaceHeld = useRef(false);
  const busy = useRef(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [overlay, setOverlay] = useState<Overlay>({ selected: [], hover: null, tops: [], sets: [] });
  const [marquee, setMarquee] = useState<Rect | null>(null);
  const [drawRect, setDrawRect] = useState<Rect | null>(null);
  const [guides, setGuides] = useState<Guide[]>([]);
  const [dropLine, setDropLine] = useState<Rect | null>(null);
  const [dropFrame, setDropFrame] = useState<Rect | null>(null);
  const [panning, setPanning] = useState(false);

  const view = useMemo(() => expand(doc.nodes), [doc]);
  // Other canvas pages stay in the document (their components still resolve) but are not drawn.
  const shown = useMemo(() => view.filter((n) => visible.has(n.id)), [view, visible]);
  const viewIn = (bp: string | null) => resolveView(store.get(), bp);

  // Media layers pause while the view moves (canvasActivity.ts). The first viewport is not a move.
  const firstViewport = useRef(true);
  useEffect(() => {
    if (firstViewport.current) firstViewport.current = false;
    else canvasMoved();
  }, [viewport.x, viewport.y, viewport.zoom]);

  // Last measured size of each top-level layer, so a placeholder keeps the size layout gave it (hug, fill).
  const sizes = useRef(new Map<string, { width: number; height: number }>());
  // Text and images change sizes when fonts and pictures finish loading; measure again then.
  const [fontsReady, setFontsReady] = useState(0);
  useEffect(() => {
    void document.fonts?.ready.then(() => setFontsReady((n) => n + 1));
    const world = worldRef.current!;
    let timer = 0;
    const onLoad = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setFontsReady((n) => n + 1), 100);
    };
    world.addEventListener('load', onLoad, true);
    return () => {
      world.removeEventListener('load', onLoad, true);
      window.clearTimeout(timer);
    };
  }, []);
  const [stageSize, setStageSize] = useState({ width: window.innerWidth, height: window.innerHeight });
  useEffect(() => {
    const stage = stageRef.current!;
    const ro = new ResizeObserver(() => setStageSize({ width: stage.clientWidth, height: stage.clientHeight }));
    ro.observe(stage);
    return () => ro.disconnect();
  }, []);
  // The window in canvas coordinates, grown by CULL_MARGIN and snapped to a coarse grid so small pans do not re-render.
  const zoom = viewport.zoom;
  const span = Math.max(stageSize.width, stageSize.height) / zoom;
  const grid = Math.max(1, span / 4);
  const win = {
    left: Math.floor((-viewport.x / zoom - span * CULL_MARGIN) / grid) * grid,
    top: Math.floor((-viewport.y / zoom - span * CULL_MARGIN) / grid) * grid,
    right: Math.ceil(((stageSize.width - viewport.x) / zoom + span * CULL_MARGIN) / grid) * grid,
    bottom: Math.ceil(((stageSize.height - viewport.y) / zoom + span * CULL_MARGIN) / grid) * grid,
  };
  const winKey = `${win.left},${win.top},${win.right},${win.bottom}`;
  const keep = useMemo(
    () => new Set(selection.map((id) => id.split('::')[0]).flatMap((id) => findPath(view, id)?.map((n) => n.id) ?? [id])),
    [selection, view],
  );
  const culled = useMemo(() => {
    const out = new Set<string>();
    if (!cull) return out;
    for (const n of shown) {
      // Component sets and pages with breakpoints draw extra frames beside themselves; they are always drawn.
      if (n.component || n.breakpoints?.length || keep.has(n.id) || n.id === editingId) continue;
      const size = sizes.current.get(n.id);
      const width = Math.max(n.width, size?.width ?? 0);
      const height = Math.max(n.height, size?.height ?? 0);
      if (n.x + width < win.left || n.x > win.right || n.y + height < win.top || n.y > win.bottom) out.add(n.id);
    }
    return out;
    // winKey stands for win.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, winKey, cull, keep, editingId]);

  const enterContext = (bp: string | null) => {
    ctx.current = bp;
    if (bp !== context) setContext(bp);
  };

  const toWorld = (clientX: number, clientY: number) => {
    const box = stageRef.current!.getBoundingClientRect();
    return { x: (clientX - box.left - vp.current.x) / vp.current.zoom, y: (clientY - box.top - vp.current.y) / vp.current.zoom };
  };

  const measure = (id: string, bp: string | null = ctx.current): Rect | null => measureEl(worldRef.current && nodeElement(worldRef.current, id, bp));

  const measureEl = (el: HTMLElement | null): Rect | null => {
    if (!el || !el.offsetParent) return null;
    const r = el.getBoundingClientRect();
    const a = toWorld(r.left, r.top);
    const round = (n: number) => Math.round(n * 2) / 2;
    return { x: round(a.x), y: round(a.y), width: round(r.width / vp.current.zoom), height: round(r.height / vp.current.zoom) };
  };

  // Layout decides real sizes (hug, fill), so the overlays read them back from the DOM. Rects are in canvas
  // coordinates, so panning and zooming alone do not measure again (that read forces a layout of the whole page).
  useLayoutEffect(() => {
    const tops: FrameLabel[] = [];
    const sets: SetBox[] = [];
    for (const n of shown) {
      if (n.type !== 'frame' || n.hidden) continue;
      const rect = measure(n.id, null);
      if (rect && !culled.has(n.id)) sizes.current.set(n.id, { width: rect.width, height: rect.height });
      const hasVariants = Boolean(n.component && isComponentSet(n));
      if (rect) tops.push({ id: n.id, bp: null, name: hasVariants ? variantLabel(n, null) : (n.name ?? n.id), component: Boolean(n.component), rect });
      if (hasVariants) {
        const box = measureEl(worldRef.current!.querySelector<HTMLElement>(`[data-variant-set="${CSS.escape(n.id)}"]`));
        if (box) sets.push({ id: n.id, name: n.name ?? n.id, count: (n.variants?.length ?? 0) + 1, rect: box });
        for (const v of n.variants ?? []) {
          const r = measure(n.id, v.id);
          if (r) tops.push({ id: n.id, bp: v.id, name: variantLabel(n, v.id), component: true, rect: r });
        }
      }
      for (const bp of n.breakpoints ?? []) {
        const r = measure(n.id, bp.id);
        if (r) tops.push({ id: n.id, bp: bp.id, name: `${bp.name} · ${bp.width}`, component: false, rect: r });
      }
    }
    setOverlay((prev) =>
      JSON.stringify(prev.tops) === JSON.stringify(tops) && JSON.stringify(prev.sets) === JSON.stringify(sets) ? prev : { ...prev, tops, sets },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, context, editingId, culled, fontsReady]);

  useLayoutEffect(() => {
    const selected = selection.map((id) => measure(id)).filter((r): r is Rect => r !== null);
    const hover = hoverId && !selection.includes(hoverId) ? measure(hoverId) : null;
    setOverlay((prev) =>
      JSON.stringify(prev.selected) === JSON.stringify(selected) && JSON.stringify(prev.hover) === JSON.stringify(hover) ? prev : { ...prev, selected, hover },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, selection, hoverId, context, editingId, culled, fontsReady]);

  useEffect(() => {
    const stage = stageRef.current!;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const box = stage.getBoundingClientRect();
      setViewport((v) => {
        if (!e.ctrlKey && !e.metaKey) return { ...v, x: v.x - e.deltaX, y: v.y - e.deltaY };
        const zoom = Math.min(32, Math.max(0.02, v.zoom * Math.exp(-e.deltaY * 0.01)));
        const px = e.clientX - box.left;
        const py = e.clientY - box.top;
        return { zoom, x: px - ((px - v.x) * zoom) / v.zoom, y: py - ((py - v.y) * zoom) / v.zoom };
      });
    };
    stage.addEventListener('wheel', onWheel, { passive: false });
    return () => stage.removeEventListener('wheel', onWheel);
  }, [setViewport]);

  useEffect(() => {
    const editable = (t: EventTarget | null) => (t as HTMLElement).matches?.('input, textarea, select, [contenteditable]');
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !editable(e.target)) {
        e.preventDefault();
        spaceHeld.current = true;
        setPanning(true);
      }
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === 'Space') {
        spaceHeld.current = false;
        setPanning(false);
      }
    };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => {
      window.removeEventListener('keydown', down);
      window.removeEventListener('keyup', up);
    };
  }, []);

  const track = (onMove: (e: PointerEvent) => void, onUp: (e: PointerEvent) => void) => {
    busy.current = true;
    const up = (e: PointerEvent) => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', up);
      busy.current = false;
      onUp(e);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', up);
  };

  const hitPath = (target: EventTarget | null): Hit | null => {
    const start = (target as HTMLElement | null)?.closest?.('[data-node-id]') as HTMLElement | null;
    if (!start) return null;
    const bp = (start.closest('[data-bp-root]') as HTMLElement | null)?.dataset.bpRoot ?? null;
    const path: string[] = [];
    let el: HTMLElement | null = start;
    while (el) {
      path.unshift(el.dataset.nodeId!);
      el = el.parentElement?.closest('[data-node-id]') as HTMLElement | null;
    }
    const lockedAt = path.findIndex((id) => findNode(view, id)?.locked);
    const open = lockedAt < 0 ? path : path.slice(0, lockedAt);
    return open.length ? { path: open, bp } : null;
  };

  /** Deepest visible, unlocked frame the point is in that can take new children. */
  const containerAt = (p: { x: number; y: number }, exclude: Set<string>): DesignNode | null => {
    const search = (list: DesignNode[]): DesignNode | null => {
      for (let i = list.length - 1; i >= 0; i--) {
        const node = list[i];
        if (node.type !== 'frame' || node.hidden || node.locked || exclude.has(node.id) || node.instanceOf !== undefined || isComposite(node.id)) continue;
        const r = measure(node.id);
        if (!r || p.x < r.x || p.y < r.y || p.x > r.x + r.width || p.y > r.y + r.height) continue;
        return search(node.children ?? []) ?? node;
      }
      return null;
    };
    return search(viewIn(ctx.current));
  };

  /** Finds where a dragged node would land among a stack's children. */
  const stackDrop = (stack: DesignNode, p: { x: number; y: number }, draggedId: string) => {
    const layout = stack.layout!;
    // Grids and wrapping stacks fill lines in reading order; a vertical line marks the place inside a line.
    const lines = layout.direction === 'grid' || Boolean(layout.wrap);
    const row = layout.direction === 'row' || lines;
    const items = (stack.children ?? [])
      .filter((c) => c.id !== draggedId && !c.hidden)
      .map((c) => measure(c.id))
      .filter((r): r is Rect => r !== null);
    const before = (r: Rect) =>
      lines ? p.y < r.y || (p.y <= r.y + r.height && p.x < r.x + r.width / 2) : row ? p.x < r.x + r.width / 2 : p.y < r.y + r.height / 2;
    let index = items.findIndex(before);
    if (index < 0) index = items.length;
    const frame = measure(stack.id)!;
    const gap = (row ? layout.gap : (layout.rowGap ?? layout.gap)) / 2;
    const last = items[items.length - 1];
    const at = items[index] ?? last;
    const anchor =
      index < items.length
        ? (row ? items[index].x : items[index].y) - gap
        : last
          ? (row ? last.x + last.width : last.y + last.height) + gap
          : row
            ? frame.x + paddingOf(layout, 'paddingLeft')
            : frame.y + paddingOf(layout, 'paddingTop');
    const line: Rect = !row
      ? { x: frame.x, y: anchor, width: frame.width, height: 0 }
      : lines && at
        ? { x: anchor, y: at.y, width: 0, height: at.height }
        : { x: anchor, y: frame.y, width: 0, height: frame.height };
    return { index, line };
  };

  const startPan = (e: ReactPointerEvent) => {
    const start = { x: e.clientX, y: e.clientY, vx: vp.current.x, vy: vp.current.y };
    setPanning(true);
    track(
      (ev) => setViewport((v) => ({ ...v, x: start.vx + ev.clientX - start.x, y: start.vy + ev.clientY - start.y })),
      () => setPanning(spaceHeld.current),
    );
  };

  const startDraw = (e: ReactPointerEvent, type: Tool) => {
    const start = toWorld(e.clientX, e.clientY);
    let rect: Rect = { x: start.x, y: start.y, width: 0, height: 0 };
    track(
      (ev) => {
        const p = toWorld(ev.clientX, ev.clientY);
        rect = { x: Math.min(start.x, p.x), y: Math.min(start.y, p.y), width: Math.abs(p.x - start.x), height: Math.abs(p.y - start.y) };
        setDrawRect(rect);
      },
      () => {
        setDrawRect(null);
        const clicked = rect.width * vp.current.zoom < 4 && rect.height * vp.current.zoom < 4;
        const size = type === 'frame' ? { width: 400, height: 300 } : type === 'text' ? { width: 40, height: 20 } : { width: 100, height: 100 };
        const parent = containerAt(start, new Set());
        const origin = parent ? measure(parent.id)! : { x: 0, y: 0 };
        const box = clicked
          ? { x: start.x - origin.x, y: start.y - origin.y, ...size }
          : { x: rect.x - origin.x, y: rect.y - origin.y, width: rect.width, height: rect.height };
        const current = store.get();
        const node = defaultNode(type, box, parent === null, current.nodes.filter((n) => n.type === 'frame').length + 1);
        if (type === 'text' && !clicked) Object.assign(node, { widthMode: 'fixed', heightMode: 'fixed' });
        store.commit({ ...current, nodes: insertNodes(current.nodes, parent?.id ?? null, [node]) });
        setSelection([node.id]);
        setTool('move');
        if (type === 'text') setEditingId(node.id);
      },
    );
  };

  const startMarquee = (e: ReactPointerEvent) => {
    enterContext(null);
    const start = toWorld(e.clientX, e.clientY);
    const base = e.shiftKey ? selection : [];
    if (!e.shiftKey) setSelection([]);
    track(
      (ev) => {
        const p = toWorld(ev.clientX, ev.clientY);
        const box = { x: Math.min(start.x, p.x), y: Math.min(start.y, p.y), width: Math.abs(p.x - start.x), height: Math.abs(p.y - start.y) };
        setMarquee(box);
        const hits = store.get().nodes.filter((n) => {
          if (n.hidden || n.locked) return false;
          const r = measure(n.id, null);
          return r && r.x < box.x + box.width && r.x + r.width > box.x && r.y < box.y + box.height && r.y + r.height > box.y;
        });
        setSelection([...new Set([...base, ...hits.map((n) => n.id)])]);
      },
      () => setMarquee(null),
    );
  };

  const startMove = (e: ReactPointerEvent, ids: string[], clickedId: string, wasSelected: boolean) => {
    const bp = ctx.current;
    const v = viewIn(bp);
    const roots = ids.filter(
      (id) =>
        !findPath(v, id)
          ?.slice(0, -1)
          .some((a) => ids.includes(a.id)),
    );
    const items = roots.map((id) => ({ node: findNode(v, id)!, parent: parentOf(v, id), rect: measure(id) })).filter((i) => i.node && i.rect) as {
      node: DesignNode;
      parent?: DesignNode;
      rect: Rect;
    }[];
    if (!items.length) return;

    const startW = toWorld(e.clientX, e.clientY);
    const startScreen = { x: e.clientX, y: e.clientY };
    const single = items.length === 1 ? items[0] : null;
    // Moving layers between parents changes every breakpoint and instance, so it is only allowed in the shared design.
    // Slot content sits in a layer of the instance, which only the main can restructure.
    const canRestructure = Boolean(single) && bp === null && !isComposite(single!.node.id) && !isComposite(single!.parent?.id ?? '');
    const exclude = new Set(roots);
    const bounds = union(items.map((i) => i.rect));
    const siblings = items[0].parent?.children ?? v;
    const parentRect = items[0].parent ? measure(items[0].parent.id) : null;
    const snapRects = [
      ...siblings
        .filter((s) => !exclude.has(s.id) && !s.hidden)
        .map((s) => measure(s.id))
        .filter((r): r is Rect => r !== null),
      ...(parentRect ? [parentRect] : []),
    ];
    let moved = false;
    let d = { x: 0, y: 0 };
    let target: DesignNode | null = single?.parent ?? null;
    let dropIndex: number | null = null;

    track(
      (ev) => {
        if (!moved && Math.hypot(ev.clientX - startScreen.x, ev.clientY - startScreen.y) < 3) return;
        if (!moved) {
          moved = true;
          store.begin();
        }
        const p = toWorld(ev.clientX, ev.clientY);
        d = { x: p.x - startW.x, y: p.y - startW.y };
        const nextGuides: Guide[] = [];

        const isTopFrame = single && !single.parent && single.node.type === 'frame';
        target = canRestructure && !isTopFrame ? containerAt(p, exclude) : (single?.parent ?? null);
        const intoStack = canRestructure && target?.layout ? stackDrop(target, p, single!.node.id) : null;
        dropIndex = intoStack?.index ?? null;
        setDropLine(intoStack?.line ?? null);
        setDropFrame(canRestructure && target && !target.layout && target.id !== single!.parent?.id ? measure(target.id) : null);

        if (!intoStack && !ev.metaKey) {
          const threshold = SNAP_PX / vp.current.zoom;
          const axis = (own: number[], others: number[]) => {
            let best: { delta: number; at: number } | null = null;
            for (const o of own)
              for (const t of others) {
                const delta = t - o;
                if (Math.abs(delta) <= threshold && (!best || Math.abs(delta) < Math.abs(best.delta))) best = { delta, at: t };
              }
            return best as { delta: number; at: number } | null;
          };
          const b = { x: bounds.x + d.x, y: bounds.y + d.y };
          const snapX = axis(
            [b.x, b.x + bounds.width / 2, b.x + bounds.width],
            snapRects.flatMap((r) => [r.x, r.x + r.width / 2, r.x + r.width]),
          );
          const snapY = axis(
            [b.y, b.y + bounds.height / 2, b.y + bounds.height],
            snapRects.flatMap((r) => [r.y, r.y + r.height / 2, r.y + r.height]),
          );
          if (snapX) d.x += snapX.delta;
          if (snapY) d.y += snapY.delta;
          const all = union([...snapRects, { ...bounds, x: bounds.x + d.x, y: bounds.y + d.y }]);
          if (snapX) nextGuides.push({ x1: snapX.at, y1: all.y, x2: snapX.at, y2: all.y + all.height });
          if (snapY) nextGuides.push({ x1: all.x, y1: snapY.at, x2: all.x + all.width, y2: snapY.at });
        }
        setGuides(nextGuides);

        if (!intoStack) {
          const free = items.filter((i) => !i.parent?.layout);
          const start = new Map(free.map((i) => [i.node.id, i.node]));
          store.preview(
            editNodes(
              store.get(),
              [...start.keys()],
              (n) => ({
                ...n,
                x: Math.round(start.get(n.id)!.x + d.x),
                y: Math.round(start.get(n.id)!.y + d.y),
              }),
              bp,
            ),
          );
        }
      },
      () => {
        setGuides([]);
        setDropLine(null);
        setDropFrame(null);
        if (!moved) {
          if (wasSelected && ids.length > 1 && !e.shiftKey) setSelection([clickedId]);
          return;
        }
        if (single && canRestructure) {
          const current = store.get();
          const parentId = single.parent?.id ?? null;
          const targetId = target?.id ?? null;
          if (dropIndex !== null && target) {
            store.preview({ ...current, nodes: moveNode(current.nodes, single.node.id, targetId, dropIndex) });
          } else if (targetId !== parentId) {
            const origin = target ? measure(target.id)! : { x: 0, y: 0 };
            const patch = { x: Math.round(single.rect.x + d.x - origin.x), y: Math.round(single.rect.y + d.y - origin.y) };
            const count = target ? (target.children ?? []).length : current.nodes.length;
            store.preview({ ...current, nodes: moveNode(current.nodes, single.node.id, targetId, count, patch) });
          }
        }
        store.save();
      },
    );
  };

  const startResize = (e: ReactPointerEvent, handle: Handle) => {
    e.stopPropagation();
    e.preventDefault();
    if (selection.length !== 1) return;
    const id = selection[0];
    const bp = ctx.current;
    const v = viewIn(bp);
    const node = findNode(v, id);
    const rect = measure(id);
    if (!node || !rect) return;
    const inFlow = Boolean(parentOf(v, id)?.layout);
    const start = toWorld(e.clientX, e.clientY);
    let moved = false;
    track(
      (ev) => {
        if (!moved) {
          moved = true;
          store.begin();
        }
        const p = toWorld(ev.clientX, ev.clientY);
        const dx = Math.round(p.x - start.x);
        const dy = Math.round(p.y - start.y);
        const patch: Partial<DesignNode> = {};
        const sizeX = (size: number) => {
          patch.width = Math.max(MIN_SIZE, size);
          patch.widthMode = 'fixed';
        };
        const sizeY = (size: number) => {
          patch.height = Math.max(MIN_SIZE, size);
          patch.heightMode = 'fixed';
        };
        if (handle.includes('e')) sizeX(rect.width + dx);
        if (handle.includes('s')) sizeY(rect.height + dy);
        if (handle.includes('w')) {
          sizeX(rect.width - dx);
          if (!inFlow) patch.x = node.x + rect.width - patch.width!;
        }
        if (handle.includes('n')) {
          sizeY(rect.height - dy);
          if (!inFlow) patch.y = node.y + rect.height - patch.height!;
        }
        store.preview(editNodes(store.get(), [id], (n) => ({ ...n, ...patch }), bp));
      },
      () => {
        if (moved) store.save();
      },
    );
  };

  const onPointerDown = (e: ReactPointerEvent) => {
    (document.activeElement as HTMLElement | null)?.blur?.();
    if (e.button === 1 || spaceHeld.current || tool === 'hand') {
      e.preventDefault();
      startPan(e);
      return;
    }
    if (e.button !== 0) return;
    e.preventDefault();
    if (DRAW_TOOLS.includes(tool)) {
      startDraw(e, tool);
      return;
    }
    const hit = hitPath(e.target);
    setPickedSet(null);
    if (!hit) {
      startMarquee(e);
      return;
    }
    const sameContext = hit.bp === context;
    enterContext(hit.bp);
    const id = pick(hit.path, sameContext ? selection : [], e.metaKey, view);
    if (e.shiftKey && sameContext) {
      setSelection(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
      return;
    }
    const wasSelected = sameContext && selection.includes(id);
    const ids = wasSelected ? selection : [id];
    if (!wasSelected) setSelection(ids);
    startMove(e, ids, id, wasSelected);
  };

  const startFrameLabel = (e: ReactPointerEvent, id: string, bp: string | null, isSet = false) => {
    e.stopPropagation();
    e.preventDefault();
    (document.activeElement as HTMLElement | null)?.blur?.();
    setPickedSet(isSet ? id : null);
    const sameContext = bp === context;
    enterContext(bp);
    const wasSelected = sameContext && selection.includes(id);
    const ids = wasSelected ? selection : [id];
    if (!wasSelected) setSelection(ids);
    startMove(e, ids, id, wasSelected);
  };

  /** The + under a set adds a variant copying the selected one, as Figma does. */
  const addSetVariant = (mainId: string) => {
    const from = selection.includes(mainId) && pickedSet !== mainId ? context : (findNode(doc.nodes, mainId)?.variants?.at(-1)?.id ?? null);
    const result = addVariant(store.get(), mainId, from);
    store.commit(result.doc);
    setPickedSet(null);
    enterContext(result.id);
    setSelection([mainId]);
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    const hit = hitPath(e.target);
    if (!hit) return;
    enterContext(hit.bp);
    const current = selection[0];
    const i = current ? hit.path.indexOf(current) : -1;
    const target = i >= 0 ? (hit.path[i + 1] ?? current) : hit.path[Math.min(1, hit.path.length - 1)];
    setSelection([target]);
    if (findNode(view, target)?.type === 'text') setEditingId(target);
  };

  const onPointerMove = (e: ReactPointerEvent) => {
    if (busy.current || tool !== 'move') return;
    const hit = hitPath(e.target);
    setHoverId(hit ? pick(hit.path, hit.bp === context ? selection : [], e.metaKey, view) : null);
  };

  const finishEdit = (id: string, text: string) => {
    setEditingId(null);
    const current = store.get();
    const value = text.replace(/\n$/, '');
    if (!value.trim()) {
      store.commit(deleteNodes(current, [id], ctx.current));
      setSelection([]);
    } else if (value !== findNode(viewIn(ctx.current), id)?.text) {
      store.commit(editNodes(current, [id], (n) => ({ ...n, text: value }), ctx.current));
    }
  };
  // A stable callback so memoized layers do not re-render just because the canvas did.
  const finishEditRef = useRef(finishEdit);
  finishEditRef.current = finishEdit;
  const onEditDone = useCallback((id: string, text: string) => finishEditRef.current(id, text), []);

  const toScreen = (r: Rect): CSSProperties => ({
    left: r.x * viewport.zoom + viewport.x,
    top: r.y * viewport.zoom + viewport.y,
    width: r.width * viewport.zoom,
    height: r.height * viewport.zoom,
  });
  const bbox = overlay.selected.length ? union(overlay.selected) : null;
  const singleSelected = selection.length === 1 && overlay.selected.length === 1 && !findNode(view, selection[0])?.locked;
  const cursor = panning || tool === 'hand' ? 'grab' : tool === 'move' ? 'default' : 'crosshair';
  const selectedIsComponent =
    selection.length === 1 && (findNode(view, selection[0])?.component || findNode(view, selection[0])?.instanceOf !== undefined || isComposite(selection[0]));

  return (
    <div
      ref={stageRef}
      className="stage"
      style={{ cursor }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onDoubleClick={onDoubleClick}
      onPointerLeave={() => setHoverId(null)}
      data-testid="stage"
    >
      <div ref={worldRef} className="world" style={{ transform: `translate(${viewport.x}px, ${viewport.y}px) scale(${viewport.zoom})` }}>
        {shown.map((node) => (
          <Fragment key={node.id}>
            <ViewportVars doc={doc} width={node.width}>
              {node.component && isComponentSet(node) ? (
                <VariantSet main={node} context={context} editingId={editingId} onEditDone={onEditDone} />
              ) : culled.has(node.id) ? (
                <Placeholder node={node} size={sizes.current.get(node.id)} />
              ) : (
                <NodeView node={node} editingId={context === null ? editingId : null} onEditDone={onEditDone} />
              )}
            </ViewportVars>
            {node.breakpoints?.map((bp, i) => (
              <div key={bp.id} data-bp-root={bp.id} style={viewportStyle(doc, bp.width)}>
                <NodeView node={atX(breakpointView(node, bp), breakpointX(node, i))} editingId={context === bp.id ? editingId : null} onEditDone={onEditDone} />
              </div>
            ))}
          </Fragment>
        ))}
      </div>
      <div className="overlay">
        {overlay.sets.map(({ id, name, count, rect }) => (
          <Fragment key={`set/${id}`}>
            {/* Grown upward in screen pixels so the variant labels always fit inside the box. */}
            <div
              className="variant-set-box"
              style={{ ...toScreen(rect), top: rect.y * viewport.zoom + viewport.y - SET_LABEL_ROOM, height: rect.height * viewport.zoom + SET_LABEL_ROOM }}
            />
            <div
              className={`frame-label component ${pickedSet === id ? 'active' : ''}`}
              style={{
                left: rect.x * viewport.zoom + viewport.x,
                top: rect.y * viewport.zoom + viewport.y - SET_LABEL_ROOM - 18,
                maxWidth: Math.max(40, rect.width * viewport.zoom),
              }}
              onPointerDown={(e) => startFrameLabel(e, id, null, true)}
              onPointerEnter={() => setHoverId(id)}
            >
              ❖ {name}
            </div>
            <div
              className="set-footer"
              style={{ left: rect.x * viewport.zoom + viewport.x, top: (rect.y + rect.height) * viewport.zoom + viewport.y + 6 }}
              data-set-footer={id}
            >
              <span>{count} 베리언트</span>
              <button aria-label="베리언트 추가" title="베리언트 추가" onPointerDown={(e) => e.stopPropagation()} onClick={() => addSetVariant(id)}>
                +
              </button>
            </div>
          </Fragment>
        ))}
        {overlay.tops.map(({ id, bp, name, component, rect }) => (
          <div
            key={`${id}/${bp}`}
            className={`frame-label ${component ? 'component' : ''} ${selection.includes(id) && context === bp ? 'active' : ''}`}
            style={{
              left: rect.x * viewport.zoom + viewport.x,
              top: rect.y * viewport.zoom + viewport.y - 18,
              maxWidth: Math.max(40, rect.width * viewport.zoom),
            }}
            onPointerDown={(e) => startFrameLabel(e, id, bp)}
            onPointerEnter={() => setHoverId(id)}
          >
            {name}
            {bp === null && review?.get(id) && (
              <span
                className={`review-badge ${review.get(id)}`}
                title={review.get(id) === 'ready' ? '사람이 검토를 마친 프레임' : '검토를 마친 뒤 바뀐 프레임'}
              >
                {review.get(id) === 'ready' ? '검토 완료' : '변경됨'}
              </span>
            )}
          </div>
        ))}
        {overlay.hover && <div className="hover-box" style={toScreen(overlay.hover)} />}
        {!editingId && overlay.selected.map((r, i) => <div key={i} className={`select-box ${selectedIsComponent ? 'component' : ''}`} style={toScreen(r)} />)}
        {bbox && !editingId && (
          <div className={`select-bounds ${selectedIsComponent ? 'component' : ''}`} style={toScreen(bbox)}>
            {singleSelected && HANDLES.map((h) => <i key={h} className={`handle ${h}`} data-handle={h} onPointerDown={(e) => startResize(e, h)} />)}
            <span className="size-badge">
              {Math.round(bbox.width)} × {Math.round(bbox.height)}
            </span>
          </div>
        )}
        {guides.map((g, i) => (
          <div key={i} className="guide" style={toScreen({ x: g.x1, y: g.y1, width: g.x2 - g.x1, height: g.y2 - g.y1 })} />
        ))}
        {dropLine && <div className="drop-line" style={toScreen(dropLine)} />}
        {dropFrame && <div className="drop-frame" style={toScreen(dropFrame)} />}
        {marquee && <div className="marquee" style={toScreen(marquee)} />}
        {drawRect && <div className="draw-box" style={toScreen(drawRect)} />}
      </div>
    </div>
  );
}
