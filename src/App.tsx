import { memo, Profiler, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import { Canvas } from './Canvas';
import type { Tool, Viewport } from './Canvas';
import { detachAll } from './ComponentPanel';
import { addVariant, isComponentSet, variantLabel } from './components';
import { DesignPanel } from './DesignPanel';
import { canvasPages, cloneNode, findNode, findPath, insertNodes, moveNode, nodesOnPage, parentOf, updateNodes } from './doc';
import type { DesignDoc, DesignNode, VariantValues } from './doc';
import { Icon } from './Icons';
import type { IconName } from './Icons';
import { LayersPanel } from './LayersPanel';
import { MotionExport, motionTarget } from './MotionExport';
import { PagesPanel } from './PagesPanel';
import { sitePages } from './render';
import {
  collectComponents,
  createComponent,
  DEFAULT_LAYOUT,
  deleteNodes,
  editNodes,
  findContext,
  isComposite,
  makeInstance,
  pageRight,
  resolveView,
} from './resolve';
import { modeStress, scaleCollection, stressDoc } from './textCheck';
import type { RuleId, StressOptions, TextLintConfig } from './textCheck';
import { CheckPanel } from './CheckPanel';
import type { CheckTab } from './CheckPanel';
import { NoteMarkers } from './NoteMarkers';
import { NotesPanel } from './NotesPanel';
import { notesOf } from './notes';
import type { Note } from './notes';
import { SystemPanel } from './SystemPanel';
import { HistoryPanel } from './HistoryPanel';
import { historyAvailable } from './history';
import type { SystemTab } from './SystemPanel';
import { transport } from './transport';
import { useDesignDoc } from './useDesignDoc';
import { useNoteAlerts, useSiteCheckRequests, useSpecRefresh } from './useAppWatch';
import { tokenVariables } from './tokens';
import { BranchPanel } from './BranchPanel';
import { reviewStates } from './review';
import { isDesktop, workspace } from './workspace';
import { captureFrame, coverFrame } from './cover';
import { benchRequested, benchRunning, lastInput, onRender, runBench } from './perf';
import { isCanvasMoving } from './canvasActivity';
import { PerfHud } from './PerfHud';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';

const TOOLS: { tool: Tool; icon: IconName; label: string }[] = [
  { tool: 'move', icon: 'move', label: '이동 (V)' },
  { tool: 'frame', icon: 'frame', label: '프레임 (F)' },
  { tool: 'rectangle', icon: 'rectangle', label: '사각형 (R)' },
  { tool: 'ellipse', icon: 'ellipse', label: '원 (O)' },
  { tool: 'text', icon: 'text', label: '텍스트 (T)' },
  { tool: 'image', icon: 'image', label: '이미지 (I)' },
  { tool: 'video', icon: 'video', label: '비디오' },
  { tool: 'lottie', icon: 'lottie', label: 'Lottie' },
  { tool: 'rive', icon: 'rive', label: 'Rive' },
  { tool: 'hand', icon: 'hand', label: '손 (H)' },
];
/**
 * The side panels re-render only when their own props change, not on every pan, zoom, or hover of the canvas.
 * Large files have thousands of layer rows, so this keeps moving around the canvas smooth.
 */
const LayersPanelMemo = memo(LayersPanel);
const DesignPanelMemo = memo(DesignPanel);
const PagesPanelMemo = memo(PagesPanel);

/** A callback that keeps one identity across renders but always runs the latest closure. */
function useStableCallback<A extends unknown[], R>(fn: (...args: A) => R): (...args: A) => R {
  const ref = useRef(fn);
  ref.current = fn;
  return useCallback((...args: A) => ref.current(...args), []);
}

const TOOL_KEYS: Record<string, Tool> = { KeyV: 'move', KeyF: 'frame', KeyR: 'rectangle', KeyO: 'ellipse', KeyT: 'text', KeyI: 'image', KeyH: 'hand' };

export function App({ workspaceName }: { workspaceName?: string } = {}) {
  const { doc, errors, status, store } = useDesignDoc();
  const [selection, setSelection] = useState<string[]>([]);
  const [context, setContext] = useState<string | null>(null);
  // A component set is selected through its label or layer row; the same main picked otherwise is its default variant.
  const [pickedSet, setPickedSet] = useState<string | null>(null);
  const [tool, setTool] = useState<Tool>('move');
  const [hoverId, setHoverId] = useState<string | null>(null);
  const [viewport, setViewportState] = useState<Viewport>({ x: 0, y: 0, zoom: 1 });
  // 점검 panel: null when closed; otherwise the font and copy scale the canvas renders (문구 tab).
  const [textCheck, setTextCheck] = useState<StressOptions | null>(null);
  const [checkTab, setCheckTab] = useState<CheckTab>('text');
  const [checkAction, setCheckAction] = useState<'reveal' | 'preview' | 'site' | undefined>();
  // 메모 and 디자인 시스템 panels share the place of the 점검 panel; one is open at a time.
  const [side, setSide] = useState<'notes' | 'system' | 'history' | 'branches' | null>(null);
  const [branchMerge, setBranchMerge] = useState<string | undefined>();
  const [historyStart, setHistoryStart] = useState<{ version?: string; frame?: string; to?: string; diff?: boolean }>({});
  const [systemTab, setSystemTab] = useState<SystemTab>('tokens');
  const [systemStart, setSystemStart] = useState<string | undefined>();
  const [noteFocus, setNoteFocus] = useState<string | null>(null);
  const [preview, setPreview] = useState<{ html: string; width: string; widths: { label: string; width: string }[] } | null>(null);
  const [notice, setNotice] = useState('');
  const [motion, setMotion] = useState<{ frame: DesignNode; top: DesignNode } | null>(null);
  const fitted = useRef(false);
  const clipboard = useRef<DesignNode[]>([]);
  // Copying a variant remembers it, so pasting into its set adds a variant there.
  const copiedVariant = useRef<{ mainId: string; variantId: string | null } | null>(null);

  const setViewport = useCallback((update: (v: Viewport) => Viewport) => setViewportState(update), []);
  const view = useMemo(() => (doc ? resolveView(doc, context) : []), [doc, context]);

  // Canvas pages (Figma's pages list): the canvas and layers show one page's top-level nodes at a time.
  const [pageId, setPageId] = useState<string | null>(null);
  const pages = useMemo(() => (doc ? canvasPages(doc) : []), [doc]);
  const currentPage = pages.some((p) => p.id === pageId) ? pageId! : (pages[0]?.id ?? '');
  const pageNodes = useMemo(() => (doc ? nodesOnPage(doc, currentPage) : []), [doc, currentPage]);
  const visible = useMemo(() => new Set(pageNodes.map((n) => n.id)), [pageNodes]);
  const pageView = useMemo(() => view.filter((n) => visible.has(n.id)), [view, visible]);

  const fit = useCallback((nodes: DesignNode[]) => {
    const stage = document.querySelector('.stage');
    if (!stage || !nodes.length) return;
    const left = Math.min(...nodes.map((n) => n.x));
    const top = Math.min(...nodes.map((n) => n.y));
    const width = Math.max(...nodes.map(pageRight)) - left;
    const height = Math.max(...nodes.map((n) => n.y + n.height)) - top;
    const box = stage.getBoundingClientRect();
    const zoom = Math.min(1, (box.width - 120) / width, (box.height - 160) / height);
    setViewportState({ zoom, x: (box.width - width * zoom) / 2 - left * zoom, y: (box.height - height * zoom) / 2 - top * zoom });
  }, []);

  useEffect(() => {
    if (doc && !fitted.current) {
      fitted.current = true;
      requestAnimationFrame(() => fit(pageNodes));
    }
  }, [doc, fit, pageNodes]);

  const switchPage = useStableCallback((id: string) => {
    if (id === currentPage) return;
    setPageId(id);
    setSelection([]);
    setContext(null);
    setPickedSet(null);
    fitted.current = false;
  });

  // A layer added to the canvas while another page is open belongs to that page.
  const knownTop = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!doc) return;
    const previous = knownTop.current;
    knownTop.current = new Set(doc.nodes.map((n) => n.id));
    if (!previous || !doc.pages?.length || currentPage === doc.pages[0].id) return;
    const fresh = new Set(doc.nodes.filter((n) => !previous.has(n.id) && n.page === undefined).map((n) => n.id));
    if (!fresh.size) return;
    store.commit({ ...doc, nodes: doc.nodes.map((n) => (fresh.has(n.id) ? { ...n, page: currentPage } : n)) }, { merge: true });
  }, [doc, currentPage, store]);

  // Layers, breakpoints, and variants can vanish through undo or an agent's edit; drop them from the selection.
  useEffect(() => {
    if (!doc) return;
    if (context && !findContext(doc.nodes, context)) setContext(null);
    if (selection.some((id) => !findNode(view, id))) setSelection(selection.filter((id) => findNode(view, id)));
    if (pickedSet && (context !== null || selection.length !== 1 || selection[0] !== pickedSet)) setPickedSet(null);
  }, [doc, view, context, selection, pickedSet]);

  const openPreview = async () => {
    const current = store.get();
    const sites = sitePages(current.nodes);
    const root = selection[0] ? findPath(view, selection[0])?.[0].id : undefined;
    const page = sites.find((p) => p.id === root) ?? sites.find((p) => visible.has(p.id)) ?? sites[0];
    const widths = [{ label: '기본', width: '100%' }, ...(page?.breakpoints ?? []).map((b) => ({ label: `${b.name} ${b.width}`, width: `${b.width}px` }))];
    try {
      // The Rust core makes the site, the same one "내보내기" writes.
      setPreview({ html: await transport.exportHtml(current, page?.id, true), width: '100%', widths });
    } catch (e) {
      setNotice(`미리보기를 만들지 못했습니다: ${String(e)}`);
    }
  };

  const exportSite = async () => {
    const result = await transport.exportSite(store.get());
    if (result.path) setNotice(`내보냄: ${result.path}`);
  };

  /** Adds an instance inside the selected frame, or at the middle of the screen. */
  const insertInstance = useStableCallback((componentId: string, values?: VariantValues) => {
    const current = store.get();
    const main = collectComponents(current.nodes).get(componentId);
    if (!main) return;
    const target = selection.length === 1 && !context ? findNode(current.nodes, selection[0]) : undefined;
    const intoFrame = target?.type === 'frame' && !target.component && target.id !== componentId;
    const stage = document.querySelector('.stage')!.getBoundingClientRect();
    const x = intoFrame ? 20 : Math.round((stage.width / 2 - viewport.x) / viewport.zoom - main.width / 2);
    const y = intoFrame ? 20 : Math.round((stage.height / 2 - viewport.y) / viewport.zoom - main.height / 2);
    const instance = makeInstance(main, x, y, values);
    store.commit({ ...current, nodes: insertNodes(current.nodes, intoFrame ? target!.id : null, [instance]) });
    setContext(null);
    setSelection([instance.id]);
  });

  useEffect(() => {
    if (!notice) return;
    const t = window.setTimeout(() => setNotice(''), 4000);
    return () => window.clearTimeout(t);
  }, [notice]);

  useEffect(() => {
    const ownLayers = () => selection.filter((id) => !isComposite(id));
    const roots = (current: DesignDoc) =>
      ownLayers().filter(
        (id) =>
          !findPath(current.nodes, id)
            ?.slice(0, -1)
            .some((a) => selection.includes(a.id)),
      );

    /** The variant of a set the selection shows, when one main is selected as a variant rather than as the set. */
    const selectedVariant = (current: DesignDoc) => {
      const main = selection.length === 1 && pickedSet !== selection[0] ? findNode(current.nodes, selection[0]) : undefined;
      if (!main?.component || !isComponentSet(main)) return;
      return { mainId: main.id, variantId: main.variants?.some((v) => v.id === context) ? context : null };
    };
    const addVariantCopy = (current: DesignDoc, from: { mainId: string; variantId: string | null }) => {
      const r = addVariant(current, from.mainId, from.variantId);
      store.commit(r.doc);
      setContext(r.id);
      setSelection([from.mainId]);
    };

    const paste = (items: DesignNode[]) => {
      if (!items.length) return;
      const current = store.get();
      const copied = copiedVariant.current;
      if (copied && findNode(current.nodes, copied.mainId) && selection.length === 1 && selection[0] === copied.mainId) {
        addVariantCopy(current, copied);
        return;
      }
      const anchor = ownLayers()[0];
      const parent = anchor ? parentOf(current.nodes, anchor) : undefined;
      const clones = items.map((n) => {
        const { slot, ...copy } = cloneNode(n);
        // Only an instance's children go in a slot.
        return { ...copy, ...(parent?.type === 'instance' && slot && { slot }), x: copy.x + 20, y: copy.y + 20 };
      });
      store.commit({ ...current, nodes: insertNodes(current.nodes, parent?.id ?? null, clones) });
      setContext(null);
      setSelection(clones.map((n) => n.id));
    };

    const reorder = (delta: number) => {
      const current = store.get();
      let nodes = current.nodes;
      for (const id of ownLayers()) {
        const parent = parentOf(nodes, id);
        const list = parent ? parent.children! : nodes;
        const i = list.findIndex((n) => n.id === id);
        nodes = moveNode(nodes, id, parent?.id ?? null, Math.max(0, Math.min(list.length - 1, i + delta)));
      }
      store.commit({ ...current, nodes });
    };

    const onKey = (e: KeyboardEvent) => {
      if (preview) {
        if (e.key === 'Escape') setPreview(null);
        return;
      }
      // While checking copy the canvas shows stressed text, so editing is paused until the check closes.
      if (textCheck) {
        if (e.key === 'Escape' && !(e.target as HTMLElement).matches('input, textarea, select')) setTextCheck(null);
        return;
      }
      const target = e.target as HTMLElement;
      if (target.matches('input, textarea, select, [contenteditable]')) return;
      const current = store.get();
      const cmd = e.metaKey || e.ctrlKey;
      const handled = () => e.preventDefault();

      if (cmd) {
        switch (e.code) {
          case 'KeyZ':
            handled();
            if (e.shiftKey) store.redo();
            else store.undo();
            return;
          case 'KeyA':
            handled();
            setSelection((parentOf(view, selection[0] ?? '')?.children ?? pageView).map((n) => n.id));
            return;
          case 'KeyC':
            handled();
            clipboard.current = roots(current).map((id) => findNode(current.nodes, id)!);
            copiedVariant.current = selectedVariant(current) ?? null;
            return;
          case 'KeyX':
            handled();
            clipboard.current = roots(current).map((id) => findNode(current.nodes, id)!);
            store.commit(deleteNodes(current, selection, context));
            setSelection([]);
            return;
          case 'KeyV':
            handled();
            paste(clipboard.current);
            return;
          case 'KeyD': {
            handled();
            // As in Figma, duplicating a variant adds one to its set; duplicating the set copies the whole component.
            const variant = selectedVariant(current);
            if (variant) addVariantCopy(current, variant);
            else {
              copiedVariant.current = null;
              paste(roots(current).map((id) => findNode(current.nodes, id)!));
            }
            return;
          }
          case 'KeyB':
            if (e.altKey) {
              handled();
              const ids = selection.filter((id) => !isComposite(id) && findNode(current.nodes, id)?.type === 'instance');
              if (!ids.length) return;
              const r = detachAll(current, ids);
              store.commit(r.doc);
              setSelection(r.ids);
            }
            return;
          case 'KeyK':
            if (e.altKey && selection.length === 1 && !isComposite(selection[0])) {
              handled();
              const result = createComponent(current, selection[0]);
              store.commit(result.doc);
              setSelection([result.id]);
            }
            return;
          case 'KeyP':
            handled();
            void openPreview();
            return;
          case 'Digit0':
            handled();
            setViewport((v) => ({ ...v, zoom: 1 }));
            return;
          case 'Equal':
            handled();
            setViewport((v) => ({ ...v, zoom: Math.min(32, v.zoom * 1.25) }));
            return;
          case 'Minus':
            handled();
            setViewport((v) => ({ ...v, zoom: Math.max(0.02, v.zoom / 1.25) }));
            return;
        }
        return;
      }

      if (e.shiftKey && e.code === 'Digit1') {
        handled();
        fit(nodesOnPage(current, currentPage));
        return;
      }
      if (e.shiftKey && e.code === 'KeyA') {
        handled();
        const frames = selection.filter((id) => findNode(view, id)?.type === 'frame');
        store.commit(editNodes(current, frames, (n) => ({ ...n, layout: n.layout ?? DEFAULT_LAYOUT }), context));
        return;
      }
      if (TOOL_KEYS[e.code] && !e.shiftKey) {
        handled();
        setTool(TOOL_KEYS[e.code]);
        return;
      }
      if (e.key === 'Escape') {
        setTool('move');
        const parent = selection[0] ? parentOf(view, selection[0]) : undefined;
        setSelection(parent ? [parent.id] : []);
        return;
      }
      if (e.code === 'BracketRight') {
        handled();
        reorder(1);
        return;
      }
      if (e.code === 'BracketLeft') {
        handled();
        reorder(-1);
        return;
      }
      if ((e.key === 'Backspace' || e.key === 'Delete') && selection.length) {
        handled();
        store.commit(deleteNodes(current, selection, context));
        setSelection([]);
        return;
      }
      const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
      if (arrows[e.key] && selection.length) {
        handled();
        const step = e.shiftKey ? 10 : 1;
        const [dx, dy] = arrows[e.key];
        store.commit(editNodes(current, selection, (n) => ({ ...n, x: n.x + dx * step, y: n.y + dy * step }), context));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // The start screen shows each design's cover frame. It is drawn from the canvas 9 s after the design opens (after
  // intro animations have played), and again after a minute without edits, while the first canvas page is open.
  const coverTaken = useRef(false);

  // 성능 표시 (⌥⌘P or the 윈도우 menu), and the scripted benchmark when the app was started with MICHELANGELO_BENCH=1.
  const [perfHud, setPerfHud] = useState(false);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // In the desktop app the 윈도우 menu owns the shortcut.
      if (!isDesktop() && e.code === 'KeyP' && e.metaKey && e.altKey) {
        e.preventDefault();
        setPerfHud((v) => !v);
      }
    };
    window.addEventListener('keydown', onKey);
    const off = isDesktop() ? listen('perf:toggle', () => setPerfHud((v) => !v)) : undefined;
    return () => {
      window.removeEventListener('keydown', onKey);
      void off?.then((u) => u());
    };
  }, []);
  const benchStarted = useRef(false);
  // MICHELANGELO_CHECK (or ?check= in the browser) opens the 점검 panel on a tab once, for scripted screenshots.
  const checkStarted = useRef(false);
  useEffect(() => {
    if (!doc || checkStarted.current) return;
    checkStarted.current = true;
    const asked = isDesktop() ? invoke<string | null>('check_on_start').catch(() => null) : Promise.resolve(new URLSearchParams(location.search).get('check'));
    void asked.then((value) => {
      const [tab, action] = (value ?? '').split(':');
      if (!['text', 'design', 'accessibility', 'writing'].includes(tab)) return;
      setCheckTab(tab as CheckTab);
      setCheckAction(action === 'reveal' || action === 'preview' || action === 'site' ? action : undefined);
      // `text:mode=large` opens 문구 점검 rendering that mode of the 글자 배율 collection.
      const scale = action?.startsWith('mode=') ? scaleCollection(doc) : undefined;
      setTextCheck(scale ? modeStress(scale, action!.slice(5)) : { fontScale: 1, lengthScale: 1 });
    });
  }, [doc]);
  // MICHELANGELO_OPEN (or ?open= in the browser) opens the 메모 or 디자인 시스템 panel once, for scripted screenshots:
  // `notes`, `notes:<note id>`, `system:<report|tokens|components|unused>[:<token or component id>]`, `layer:<layer id>[:<zoom>]`,
  // `history[:<version id>[:<frame id>]]`, `code:<layer id>[:<zoom>[:<framework>[:component|css]]]` (opens its code),
  // or `codecheck:<main id>` (checks it against its code source).
  const openStarted = useRef(false);
  useEffect(() => {
    if (!doc || openStarted.current) return;
    openStarted.current = true;
    const asked = isDesktop() ? invoke<string | null>('open_on_start').catch(() => null) : Promise.resolve(new URLSearchParams(location.search).get('open'));
    void asked.then((value) => {
      const [panel, a, b, c, d] = (value ?? '').split(':');
      if (panel === 'notes') {
        setSide('notes');
        const note = notesOf(store.get()).find((n) => n.id === a);
        if (note) revealNote(note);
      } else if (panel === 'layer' && a) {
        reveal({ nodeId: a, zoom: Number(b) || undefined });
      } else if (panel === 'history') {
        setHistoryStart({ version: a || undefined, frame: b || undefined, to: c || undefined, diff: d === 'diff' });
        setSide('history');
      } else if (panel === 'branches') {
        if (a) setSelection([a]);
        setBranchMerge(b || undefined);
        setSide('branches');
      } else if ((panel === 'code' || panel === 'codecheck') && a) {
        reveal({ nodeId: a, zoom: Number(b) || undefined });
        // `code:<id>[:<zoom>[:<react|vue|svelte|html>[:component|css]]]`, or `codecheck:<id>` (코드와 맞춰 보기).
        const detail = panel === 'code' ? [a, c ?? '', d ?? ''].join('|') : a;
        window.setTimeout(() => window.dispatchEvent(new CustomEvent(`michelangelo:${panel}`, { detail })), 600);
      } else if (panel === 'system' && ['report', 'tokens', 'components', 'unused'].includes(a)) {
        setSystemTab(a as SystemTab);
        setSystemStart(b || undefined);
        setSide('system');
      }
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc]);
  useEffect(() => {
    if (!doc || benchStarted.current) return;
    benchStarted.current = true;
    void benchRequested().then((yes) => {
      // The HUD would take the frames the benchmark is measuring, so it stays off.
      if (yes) void runBench();
    });
  }, [doc]);
  useEffect(() => {
    if (!doc || !isDesktop()) return;
    const timer = window.setTimeout(
      async () => {
        // Drawing the cover takes a moment of the main thread, so it waits for a quiet spell: no input for 2 s
        // and the canvas still. It never runs during the benchmark.
        if (benchRunning()) return;
        for (let tries = 0; Date.now() - lastInput() < 2000 || isCanvasMoving(); tries++) {
          if (tries > 120) return;
          await new Promise((r) => setTimeout(r, 500));
        }
        const current = store.get();
        const frame = coverFrame(current, resolveView(current, null));
        if (!frame) return;
        try {
          const bytes = await captureFrame(frame);
          if (!bytes) return;
          await workspace.saveThumbnail(bytes);
          coverTaken.current = true;
        } catch (e) {
          console.warn('[michelangelo] could not draw the cover picture', e);
        }
      },
      coverTaken.current ? 60000 : 9000,
    );
    return () => window.clearTimeout(timer);
  }, [doc, currentPage, store]);

  const active = doc ? findContext(doc.nodes, context) : undefined;
  const selectedTop = useMemo(() => selection.filter((id) => visible.has(id)), [selection, visible]);
  const pagesPanel = useMemo(
    () => (doc ? <PagesPanelMemo doc={doc} store={store} current={currentPage} setCurrent={switchPage} selectedTop={selectedTop} /> : null),
    [doc, store, currentPage, switchPage, selectedTop],
  );
  const canvasDoc = useMemo(() => (doc && textCheck ? stressDoc(doc, textCheck) : doc), [doc, textCheck]);

  // Design values are CSS variables on the page root, so the canvas, thumbnails, and captures all resolve them. While
  // 문구 점검 renders a 글자 배율 mode, they are that mode's values.
  const tokens = canvasDoc?.tokens;
  const theme = canvasDoc?.theme;
  const tokenCollections = canvasDoc?.tokenCollections;
  const modes = canvasDoc?.modes;
  const extended = canvasDoc?.extended;
  useEffect(() => {
    const vars = tokenVariables({ tokens, theme, tokenCollections, modes, extended });
    const root = document.documentElement.style;
    for (const [k, v] of Object.entries(vars)) root.setProperty(k, v);
    return () => Object.keys(vars).forEach((k) => root.removeProperty(k));
  }, [tokens, theme, tokenCollections, modes, extended]);

  // Reviewed frames hash their content; that waits for a quiet moment so it never slows an edit down.
  const reviewDoc = useDeferredValue(doc);
  const review = useMemo(() => (reviewDoc?.nodes.some((n) => n.status === 'ready') ? reviewStates(reviewDoc) : undefined), [reviewDoc]);

  /**
   * Shows a layer a check points at: its canvas page, its breakpoint or variant, selected, and in the
   * middle of the canvas. The layer may not be drawn yet (another page, or culled), so it looks again
   * for a few frames, first centering its page frame.
   */
  const reveal = useStableCallback(
    ({ nodeId, context: ctx, page, zoom: wanted }: { nodeId: string; context?: string | null; page?: string; zoom?: number }) => {
      const current = store.get();
      const top = findPath(resolveView(current, ctx ?? null), nodeId)?.[0] ?? findPath(current.nodes, nodeId.split('::')[0])?.[0];
      const onPage = page || (top ? canvasPages(current).find((p) => nodesOnPage(current, p.id).some((n) => n.id === top.id))?.id : undefined);
      if (onPage && onPage !== currentPage) setPageId(onPage);
      setContext(ctx ?? null);
      setSelection([nodeId]);
      const center = (id: string, tries: number, last = false) => {
        const stage = document.querySelector<HTMLElement>('.stage');
        // In a breakpoint or variant, the layer as that view draws it.
        const inView = ctx ? stage?.querySelector<HTMLElement>(`[data-bp-root="${CSS.escape(ctx)}"] [data-node-id="${CSS.escape(id)}"]`) : null;
        const el = inView ?? stage?.querySelector<HTMLElement>(`[data-node-id="${CSS.escape(id)}"]`);
        if (!stage || !el) {
          if (tries > 0) requestAnimationFrame(() => center(id, tries - 1, last));
          else if (top && id !== top.id && !last) center(top.id, 0);
          return;
        }
        const s = stage.getBoundingClientRect();
        const r = el.getBoundingClientRect();
        setViewportState((v) => {
          const w = r.width / v.zoom;
          const h = r.height / v.zoom;
          // Small layers get closer, large ones fit; otherwise the zoom stays.
          const fits = r.width > 16 && r.height > 8 && r.width < s.width * 0.8 && r.height < s.height * 0.8;
          const zoom = wanted ?? (fits ? v.zoom : Math.min(2, (s.width * 0.5) / Math.max(w, 1), (s.height * 0.5) / Math.max(h, 1)));
          const cx = (r.left - s.left - v.x) / v.zoom + w / 2;
          const cy = (r.top - s.top - v.y) / v.zoom + h / 2;
          return { zoom, x: s.width / 2 - cx * zoom, y: s.height / 2 - cy * zoom };
        });
        // A layer inside a frame that was culled is drawn once the frame comes into view.
        if (id !== nodeId) requestAnimationFrame(() => requestAnimationFrame(() => center(nodeId, 2, true)));
      };
      requestAnimationFrame(() => center(nodeId, 3));
    },
  );

  /** The canvas point in the middle of the screen. */
  const screenCenter = () => {
    const box = document.querySelector('.stage')?.getBoundingClientRect();
    const w = box?.width ?? 0;
    const h = box?.height ?? 0;
    return { x: (w / 2 - viewport.x) / viewport.zoom, y: (h / 2 - viewport.y) / viewport.zoom };
  };

  /** Shows a note: its layer, or its spot on the canvas, with the note picked in the 메모 panel. */
  const revealNote = useStableCallback((note: Note) => {
    setNoteFocus(note.id);
    setSide('notes');
    setTextCheck(null);
    if (note.layer) {
      reveal({ nodeId: note.layer, context: note.context ?? null });
      return;
    }
    if (note.page && note.page !== currentPage && pages.some((p) => p.id === note.page)) setPageId(note.page);
    setSelection([]);
    requestAnimationFrame(() => {
      const box = document.querySelector('.stage')?.getBoundingClientRect();
      if (!box) return;
      setViewportState((v) => ({ ...v, x: box.width / 2 - (note.x ?? 0) * v.zoom, y: box.height / 2 - (note.y ?? 0) * v.zoom }));
    });
  });

  const openNotes = doc ? notesOf(doc).filter((n) => !n.resolved).length : 0;
  const openReviews = (doc?.reviews ?? []).filter((r) => r.status === 'open' || r.status === 'changes').length;
  const newNotes = useNoteAlerts(doc, store, side === 'notes', setNotice);
  useSiteCheckRequests(store, setNotice);
  useSpecRefresh(doc, store, setNotice);

  const saveTextLint = (config: TextLintConfig) => store.commit({ ...store.get(), textLint: config } as DesignDoc);
  const setLayerRule = (id: string, rule: RuleId, value: number | undefined) => {
    const current = store.get();
    store.commit(
      {
        ...current,
        nodes: updateNodes(current.nodes, [id], (n) => {
          const lint = { ...(n as DesignNode & { lint?: Record<string, unknown> }).lint };
          if (value === undefined) delete lint[rule];
          else lint[rule] = value;
          const { lint: _old, ...rest } = n as DesignNode & { lint?: unknown };
          return (Object.keys(lint).length ? { ...rest, lint } : rest) as DesignNode;
        }),
      },
      { merge: true },
    );
  };

  return (
    <div className={`app ${window.designApi ? 'native' : ''}`}>
      <header className="topbar">
        {workspaceName ? (
          <button className="brand brand-home" title="시작 화면: 새로 만들기·최근 항목 (⌘N)" onClick={() => void workspace.home()}>
            <Icon name="frame" size={12} />
            <span>{workspaceName}</span>
          </button>
        ) : (
          <div className="brand">Michelangelo</div>
        )}
        {active && (
          <button
            className={`bp-chip ${active.kind}`}
            onClick={() => setContext(null)}
            title={active.kind === 'variant' ? '기본 베리언트로 돌아가기' : '기본 레이아웃으로 돌아가기'}
          >
            {active.kind === 'variant'
              ? `${active.owner.name ?? active.owner.id} · ${variantLabel(active.owner, active.entry.id)} 베리언트`
              : `${active.entry.name} ${active.entry.width}`}{' '}
            편집 중 <Icon name="close" size={11} />
          </button>
        )}
        <div className="doc-status">
          {status}
          {notice && ` · ${notice}`}
        </div>
        <div className="top-actions">
          <button className="zoom" aria-label="화면에 맞추기" onClick={() => fit(nodesOnPage(store.get(), currentPage))}>
            {Math.round(viewport.zoom * 100)}%
          </button>
          <button
            className={`ghost ${side === 'notes' ? 'on' : ''}`}
            aria-pressed={side === 'notes'}
            title="리뷰 메모: 사람이 남기고 AI가 고쳐서 닫아요"
            onClick={() => {
              setTextCheck(null);
              setSide(side === 'notes' ? null : 'notes');
            }}
          >
            <Icon name="note" size={14} />
            메모{openNotes > 0 && <span className="count-badge">{openNotes}</span>}
            {newNotes > 0 && (
              <span className="count-badge fresh" title="밖에서 새로 온 메모와 답글">
                새 {newNotes}
              </span>
            )}
          </button>
          {historyAvailable() && (
            <button
              className={`ghost ${side === 'history' ? 'on' : ''}`}
              aria-pressed={side === 'history'}
              title="버전 기록: 저장한 버전과 비교하고 되돌려요"
              onClick={() => {
                setTextCheck(null);
                setHistoryStart({});
                setSide(side === 'history' ? null : 'history');
              }}
            >
              <Icon name="history" size={14} />
              기록
            </button>
          )}
          {historyAvailable() && (
            <button
              className={`ghost ${side === 'branches' ? 'on' : ''}`}
              aria-pressed={side === 'branches'}
              title="브랜치와 검토 요청: 메인을 두고 시안을 따로 고치고, 승인을 받아 합쳐요"
              onClick={() => {
                setTextCheck(null);
                setSide(side === 'branches' ? null : 'branches');
              }}
            >
              <Icon name="branch" size={14} />
              브랜치
              {openReviews > 0 && <span className="count-badge">{openReviews}</span>}
            </button>
          )}
          <button
            className={`ghost ${side === 'system' ? 'on' : ''}`}
            aria-pressed={side === 'system'}
            title="토큰과 컴포넌트를 어디서 쓰는지, 안 쓰는 것, 팔레트와 스펙 시트"
            onClick={() => {
              setTextCheck(null);
              setSystemStart(undefined);
              setSide(side === 'system' ? null : 'system');
            }}
          >
            <Icon name="library" size={14} />
            디자인 시스템
          </button>
          <button
            className={`ghost ${textCheck ? 'on' : ''}`}
            aria-pressed={Boolean(textCheck)}
            onClick={() => {
              setSide(null);
              setTextCheck(textCheck ? null : { fontScale: 1, lengthScale: 1 });
            }}
          >
            <Icon name="check" size={14} />
            점검
          </button>
          <button
            className="ghost"
            title="선택한 프레임을 Lottie·동영상으로"
            onClick={() => {
              const t = motionTarget(view, selection, visible, findPath);
              if (t) setMotion(t);
              else setNotice('내보낼 프레임이 없습니다');
            }}
          >
            <Icon name="lottie" size={14} />
            모션
          </button>
          <button className="ghost" onClick={exportSite}>
            <Icon name="download" size={14} />
            내보내기
          </button>
          <button className="primary" onClick={openPreview}>
            <Icon name="play" size={12} />
            미리보기
          </button>
        </div>
      </header>
      {errors.length > 0 && (
        <div className="errors" role="alert">
          <strong>design/page.json이 잘못되어 마지막 정상 상태를 유지하고 있습니다</strong>
          {errors.map((error) => (
            <div key={error}>{error}</div>
          ))}
        </div>
      )}
      <main>
        {doc && (
          <Profiler id="layers" onRender={onRender}>
            <LayersPanelMemo
              doc={doc}
              store={store}
              selection={selection}
              setSelection={setSelection}
              context={context}
              setContext={setContext}
              setHoverId={setHoverId}
              onInsertInstance={insertInstance}
              setPickedSet={setPickedSet}
              visible={visible}
              pages={pagesPanel}
            />
          </Profiler>
        )}
        <div className="stage-wrap">
          {canvasDoc && (
            <Profiler id="canvas" onRender={onRender}>
              <Canvas
                doc={canvasDoc}
                store={store}
                selection={selection}
                setSelection={setSelection}
                context={context}
                setContext={setContext}
                tool={tool}
                setTool={setTool}
                hoverId={hoverId}
                setHoverId={setHoverId}
                viewport={viewport}
                setViewport={setViewport}
                pickedSet={pickedSet}
                setPickedSet={setPickedSet}
                visible={visible}
                cull={!(textCheck && checkTab === 'text') && !motion}
                review={review}
              />
            </Profiler>
          )}
          {doc && textCheck && (
            <CheckPanel
              tab={checkTab}
              setTab={setCheckTab}
              startAction={checkAction}
              currentPage={currentPage}
              doc={doc}
              viewport={viewport}
              stress={textCheck}
              setStress={setTextCheck}
              selectedId={selection.length === 1 ? selection[0] : null}
              onSelect={(id, ctx) => {
                setContext(ctx);
                setSelection([id]);
              }}
              onReveal={reveal}
              onApply={(next) => store.commit(next)}
              onUndo={() => store.undo()}
              onSaveConfig={saveTextLint}
              onSetLayerRule={setLayerRule}
              onClose={() => setTextCheck(null)}
            />
          )}
          {doc && !textCheck && <NoteMarkers doc={doc} viewport={viewport} currentPage={currentPage} onPick={revealNote} />}
          {doc && !textCheck && side === 'notes' && (
            <NotesPanel
              doc={doc}
              selectedId={selection.length === 1 ? selection[0] : null}
              context={context}
              currentPage={currentPage}
              center={screenCenter}
              focusId={noteFocus}
              onCommit={(next) => store.commit(next)}
              onReveal={revealNote}
              onClose={() => setSide(null)}
            />
          )}
          {doc && !textCheck && side === 'system' && (
            <SystemPanel
              key={systemTab}
              doc={doc}
              tab={systemTab}
              setTab={(t) => {
                setSystemStart(undefined);
                setSystemTab(t);
              }}
              currentPage={currentPage}
              startWith={systemStart}
              onCommit={(next) => store.commit(next)}
              onReveal={reveal}
              onNotice={setNotice}
              onClose={() => setSide(null)}
            />
          )}
          {doc && !textCheck && side === 'branches' && (
            <BranchPanel
              doc={doc}
              store={store}
              selectedFrame={selection.length === 1 && doc.nodes.some((n) => n.id === selection[0] && n.type === 'frame') ? selection[0] : null}
              startMerge={branchMerge}
              onNotice={setNotice}
              onClose={() => setSide(null)}
            />
          )}
          {doc && !textCheck && side === 'history' && (
            <HistoryPanel
              doc={doc}
              store={store}
              startWith={historyStart.version}
              startFrame={historyStart.frame}
              startTo={historyStart.to}
              startDiff={historyStart.diff}
              onReveal={reveal}
              onNotice={setNotice}
              onClose={() => setSide(null)}
            />
          )}
          <div className="toolbar" role="toolbar">
            {TOOLS.map(({ tool: t, icon, label }) => (
              <button key={t} className={tool === t ? 'active' : ''} title={label} aria-label={label} aria-pressed={tool === t} onClick={() => setTool(t)}>
                <Icon name={icon} size={18} />
              </button>
            ))}
          </div>
        </div>
        {doc && (
          <Profiler id="design" onRender={onRender}>
            <DesignPanelMemo
              doc={doc}
              store={store}
              selection={selection}
              zoom={viewport.zoom}
              context={context}
              setContext={setContext}
              setSelection={setSelection}
              pickedSet={pickedSet}
            />
          </Profiler>
        )}
      </main>
      {perfHud && <PerfHud onClose={() => setPerfHud(false)} />}
      {motion && doc && (
        <MotionExport doc={doc} frame={motion.frame} top={motion.top} page={currentPage} store={store} onClose={() => setMotion(null)} onNotice={setNotice} />
      )}
      {preview && (
        <div className="preview" role="dialog" aria-label="미리보기">
          <div className="preview-bar">
            <div className="segmented">
              {preview.widths.map((p) => (
                <button key={p.label} className={preview.width === p.width ? 'active' : ''} onClick={() => setPreview({ ...preview, width: p.width })}>
                  {p.label}
                </button>
              ))}
            </div>
            <button className="icon-btn" aria-label="미리보기 닫기" onClick={() => setPreview(null)}>
              <Icon name="close" />
            </button>
          </div>
          <div className="preview-body">
            <iframe title="미리보기" sandbox="allow-scripts" srcDoc={preview.html} style={{ width: preview.width }} />
          </div>
        </div>
      )}
    </div>
  );
}
