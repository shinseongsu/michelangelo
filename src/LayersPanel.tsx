import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { DragEvent, MutableRefObject, ReactNode } from 'react';
import { isComponentSet, mainValues, variantProps } from './components';
import { findNode, findPath, moveNode, parentOf, updateNodes } from './doc';
import type { DesignDoc, DesignNode, VariantValues } from './doc';
import { Icon } from './Icons';
import type { IconName } from './Icons';
import { collectComponents, editNodes, isComposite, isInContext, resolveView } from './resolve';
import { Thumbnail } from './Thumbnail';
import type { Store } from './useDesignDoc';

type Drop = { id: string; where: 'above' | 'below' | 'inside' };

interface Props {
  doc: DesignDoc;
  store: Store;
  selection: string[];
  setSelection: (ids: string[]) => void;
  context: string | null;
  setContext: (bp: string | null) => void;
  setHoverId: (id: string | null) => void;
  onInsertInstance: (componentId: string, values?: VariantValues) => void;
  setPickedSet: (id: string | null) => void;
  /** Top-level node ids on the current canvas page; only these are listed. */
  visible: Set<string>;
  /** The pages list, shown above the layers as in Figma. */
  pages: ReactNode;
}

/** Figma's asset detail: a preview, the variant count, property pickers, and the insert button. */
function AssetPopover({
  doc,
  main,
  top,
  onInsert,
  onClose,
}: {
  doc: DesignDoc;
  main: DesignNode;
  top: number;
  onInsert: (values?: VariantValues) => void;
  onClose: () => void;
}) {
  const [values, setValues] = useState<VariantValues>(() => mainValues(main));
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);
  const count = (main.variants?.length ?? 0) + 1;
  return (
    <div
      className="popover asset-popover"
      role="dialog"
      aria-label={`${main.name ?? main.id} 컴포넌트`}
      style={{ top: Math.max(48, Math.min(top, window.innerHeight - 420)) }}
    >
      <div className="popover-head">
        <strong>
          <Icon name="component" size={12} /> {main.name ?? main.id}
        </strong>
        <button className="icon-btn" aria-label="닫기" onClick={onClose}>
          <Icon name="close" size={12} />
        </button>
      </div>
      <div className="asset-preview">
        <Thumbnail doc={doc} componentId={main.id} values={values} size={216} />
      </div>
      {main.description && <p className="asset-desc">{main.description}</p>}
      {isComponentSet(main) && <div className="muted">{count}개의 베리언트 포함</div>}
      {variantProps(main).map((p) => (
        <label key={p.id} className="prop-row">
          <span>{p.name}</span>
          <select aria-label={p.name} value={values[p.name]} onChange={(e) => setValues({ ...values, [p.name]: e.target.value })}>
            {p.values!.map((v) => (
              <option key={v} value={v}>
                {v}
              </option>
            ))}
          </select>
          <i />
        </label>
      ))}
      <button className="primary insert-btn" onClick={() => onInsert(isComponentSet(main) ? values : undefined)}>
        인스턴스 삽입
      </button>
    </div>
  );
}

const iconFor = (node: DesignNode): IconName =>
  node.instanceOf !== undefined ? 'instance' : node.component ? 'component' : node.type === 'instance' ? 'instance' : node.type;

interface RowActions {
  select(id: string, add: boolean): void;
  toggle(id: string): void;
  setDrop(drop: Drop | null): void;
  drop(dragged: string): void;
  rename(id: string | null): void;
  finishRename(id: string, name: string): void;
  toggleLock(id: string): void;
  toggleHidden(id: string, hidden: boolean): void;
  hover(id: string | null): void;
}

interface RowProps {
  node: DesignNode;
  depth: number;
  open: boolean;
  hasKids: boolean;
  active: boolean;
  dropWhere: Drop['where'] | null;
  renaming: boolean;
  /** Latest handlers; a stable ref so a row does not re-render when only the panel's closures change. */
  actions: MutableRefObject<RowActions>;
}

const LayerRow = memo(function LayerRow({ node, depth, open, hasKids, active, dropWhere, renaming, actions }: RowProps) {
  const a = () => actions.current;
  const insideInstance = isComposite(node.id);
  const onDragOver = (e: DragEvent) => {
    e.preventDefault();
    const box = e.currentTarget.getBoundingClientRect();
    const ratio = (e.clientY - box.top) / box.height;
    const canHold = node.type === 'frame' && node.instanceOf === undefined && !insideInstance;
    const where = canHold && ratio > 0.25 && ratio < 0.75 ? 'inside' : ratio < 0.5 ? 'above' : 'below';
    a().setDrop({ id: node.id, where });
  };
  const kind = node.instanceOf !== undefined || insideInstance ? 'instance' : node.component ? 'component' : '';
  return (
    <div
      className={`layer ${kind} ${active ? 'active' : ''} ${node.hidden ? 'dim' : ''} ${dropWhere ? `drop-${dropWhere}` : ''}`}
      style={{ paddingLeft: 8 + depth * 16 }}
      draggable={!renaming && !insideInstance}
      onDragStart={(e) => e.dataTransfer.setData('text/layer', node.id)}
      onDragOver={onDragOver}
      onDragLeave={() => a().setDrop(null)}
      onDrop={(e) => {
        e.preventDefault();
        a().drop(e.dataTransfer.getData('text/layer'));
      }}
      onClick={(e) => a().select(node.id, e.shiftKey || e.metaKey)}
      onDoubleClick={() => !insideInstance && a().rename(node.id)}
      onPointerEnter={() => a().hover(node.id)}
      onPointerLeave={() => a().hover(null)}
    >
      <button
        className={`caret ${open ? 'open' : ''}`}
        style={{ visibility: hasKids ? 'visible' : 'hidden' }}
        aria-label="펼치기"
        onClick={(e) => {
          e.stopPropagation();
          a().toggle(node.id);
        }}
      >
        <Icon name="caret" size={10} />
      </button>
      <span className="layer-icon">
        <Icon name={iconFor(node)} size={13} />
      </span>
      {renaming ? (
        <input
          autoFocus
          className="rename"
          defaultValue={node.name ?? node.id}
          onClick={(e) => e.stopPropagation()}
          onBlur={(e) => a().finishRename(node.id, e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
          }}
        />
      ) : (
        <span className="layer-name">{node.name ?? node.id}</span>
      )}
      <span className="layer-actions">
        {!insideInstance && (
          <button
            aria-label="잠금"
            className={node.locked ? 'on' : ''}
            onClick={(e) => {
              e.stopPropagation();
              a().toggleLock(node.id);
            }}
          >
            <Icon name={node.locked ? 'lock' : 'unlock'} size={12} />
          </button>
        )}
        <button
          aria-label="숨기기"
          className={node.hidden ? 'on' : ''}
          onClick={(e) => {
            e.stopPropagation();
            a().toggleHidden(node.id, Boolean(node.hidden));
          }}
        >
          <Icon name={node.hidden ? 'eyeOff' : 'eye'} size={12} />
        </button>
      </span>
    </div>
  );
});

/** Matches `.layer` height in styles.css. */
const ROW_HEIGHT = 28;
/** Rows drawn above and below the visible ones, so fast scrolling does not show gaps. */
const OVERSCAN = 20;

export function LayersPanel({ doc, store, selection, setSelection, context, setContext, setHoverId, onInsertInstance, setPickedSet, visible, pages }: Props) {
  const [asset, setAsset] = useState<{ id: string; top: number } | null>(null);
  const [tab, setTab] = useState<'layers' | 'assets'>('layers');
  // Holds rows toggled from their default: instances start collapsed, as in Figma, everything else open.
  const [toggled, setToggled] = useState<Set<string>>(new Set());
  const [renaming, setRenaming] = useState<string | null>(null);
  const [drop, setDrop] = useState<Drop | null>(null);
  const view = useMemo(() => resolveView(doc, context), [doc, context]);
  const components = useMemo(() => [...collectComponents(doc.nodes).values()], [doc]);

  const select = (id: string, add: boolean) => {
    // Layers outside the active breakpoint's page or variant's main are edited in the shared design.
    if (context && !isInContext(doc, context, id)) setContext(null);
    setSelection(add ? [...new Set([...selection, id])] : [id]);
    // The main's row stands for the whole component set, as the set's row does in Figma.
    const node = findNode(doc.nodes, id);
    setPickedSet(!add && node?.component && isComponentSet(node) && !context ? id : null);
  };

  const patch = (id: string, change: Partial<DesignNode>) => store.commit(editNodes(store.get(), [id], (n) => ({ ...n, ...change }), context));

  const applyDrop = (dragged: string, target: Drop) => {
    const current = store.get();
    if (dragged === target.id || isComposite(dragged) || isComposite(target.id)) return;
    if (findPath(current.nodes, target.id)?.some((n) => n.id === dragged)) return;
    const targetNode = findPath(current.nodes, target.id)?.at(-1);
    if (!targetNode) return;
    if (target.where === 'inside') {
      if (targetNode.type !== 'frame') return;
      store.commit({
        ...current,
        nodes: moveNode(current.nodes, dragged, targetNode.id, (targetNode.children ?? []).filter((c) => c.id !== dragged).length, { slot: undefined }),
      });
      return;
    }
    const parent = parentOf(current.nodes, target.id) ?? null;
    const siblings = (parent ? parent.children! : current.nodes).filter((n) => n.id !== dragged);
    const i = siblings.findIndex((n) => n.id === target.id);
    const reversed = !parent?.layout;
    const after = (target.where === 'above') === reversed;
    // Only an instance's children go in a slot.
    store.commit({
      ...current,
      nodes: moveNode(current.nodes, dragged, parent?.id ?? null, after ? i + 1 : i, parent?.type === 'instance' ? {} : { slot: undefined }),
    });
  };

  const selectedPath = useMemo(() => new Set(selection.flatMap((id) => (findPath(view, id) ?? []).slice(0, -1).map((n) => n.id))), [selection, view]);

  // Rows are flat and memoized, so an edit re-renders only the rows whose node or state changed.
  const actions = useRef<RowActions>(null!);
  actions.current = {
    select,
    toggle: (id) =>
      setToggled((prev) => {
        const next = new Set(prev);
        if (next.has(id)) next.delete(id);
        else next.add(id);
        return next;
      }),
    setDrop,
    drop: (dragged) => {
      if (dropRef.current) applyDrop(dragged, dropRef.current);
      setDrop(null);
    },
    rename: setRenaming,
    finishRename: (id, name) => {
      store.commit({ ...store.get(), nodes: updateNodes(store.get().nodes, [id], (n) => ({ ...n, name })) });
      setRenaming(null);
    },
    toggleLock: (id) => store.commit({ ...store.get(), nodes: updateNodes(store.get().nodes, [id], (n) => ({ ...n, locked: !n.locked })) }),
    toggleHidden: (id, hidden) => patch(id, { hidden: !hidden }),
    hover: setHoverId,
  };
  const dropRef = useRef(drop);
  dropRef.current = drop;
  // The tree as a flat list of rows. Only the rows near the panel's scroll position are put in the DOM: a page
  // can have tens of thousands of layers, and drawing them all made switching pages and selecting slow.
  const items = useMemo(() => {
    const out: { node: DesignNode; depth: number; open: boolean; hasKids: boolean }[] = [];
    const walk = (nodes: DesignNode[], parent: DesignNode | undefined, depth: number) => {
      const ordered = parent?.layout ? nodes : [...nodes].reverse();
      for (const node of ordered) {
        const open = selectedPath.has(node.id) || (node.instanceOf !== undefined ? toggled.has(node.id) : !toggled.has(node.id));
        const hasKids = Boolean(node.children?.length);
        out.push({ node, depth, open, hasKids });
        if (hasKids && open) walk(node.children!, node, depth + 1);
      }
    };
    walk(
      view.filter((n) => visible.has(n.id)),
      undefined,
      0,
    );
    return out;
  }, [view, visible, selectedPath, toggled]);

  const panelRef = useRef<HTMLElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState({ start: 0, end: 60 });
  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (!panel) return;
    let frame = 0;
    const update = () => {
      frame = 0;
      const list = listRef.current;
      if (!list) return;
      const top = list.getBoundingClientRect().top - panel.getBoundingClientRect().top;
      const start = Math.max(0, Math.floor(-top / ROW_HEIGHT) - OVERSCAN);
      const end = Math.ceil((panel.clientHeight - top) / ROW_HEIGHT) + OVERSCAN;
      setRange((r) => (r.start === start && r.end === end ? r : { start, end }));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    update();
    panel.addEventListener('scroll', schedule, { passive: true });
    const ro = new ResizeObserver(schedule);
    ro.observe(panel);
    return () => {
      panel.removeEventListener('scroll', schedule);
      ro.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [tab]);

  // Selecting a layer on the canvas scrolls its row into view, as long rows lists are only partly drawn.
  const lastSelected = selection.at(-1);
  useEffect(() => {
    const panel = panelRef.current;
    const list = listRef.current;
    if (!panel || !list || !lastSelected) return;
    const i = items.findIndex((it) => it.node.id === lastSelected);
    if (i < 0) return;
    const listTop = list.getBoundingClientRect().top - panel.getBoundingClientRect().top + panel.scrollTop;
    const rowTop = listTop + i * ROW_HEIGHT;
    if (rowTop < panel.scrollTop || rowTop + ROW_HEIGHT > panel.scrollTop + panel.clientHeight) {
      panel.scrollTop = rowTop - panel.clientHeight / 3;
    }
    // Only when the selection changes, not on every edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lastSelected]);

  const start = Math.min(range.start, items.length);
  const end = Math.min(Math.max(range.end, start), items.length);
  const rows = items
    .slice(start, end)
    .map(({ node, depth, open, hasKids }) => (
      <LayerRow
        key={node.id}
        node={node}
        depth={depth}
        open={open}
        hasKids={hasKids}
        active={selection.includes(node.id)}
        dropWhere={drop?.id === node.id ? drop.where : null}
        renaming={renaming === node.id}
        actions={actions}
      />
    ));

  return (
    <aside className="panel left" ref={panelRef}>
      <div className="tabs" role="tablist">
        <button role="tab" aria-selected={tab === 'layers'} className={tab === 'layers' ? 'active' : ''} onClick={() => setTab('layers')}>
          레이어
        </button>
        <button role="tab" aria-selected={tab === 'assets'} className={tab === 'assets' ? 'active' : ''} onClick={() => setTab('assets')}>
          에셋
        </button>
      </div>
      {tab === 'layers' && pages}
      {tab === 'layers' && (
        <div className="layers" ref={listRef} style={{ paddingTop: start * ROW_HEIGHT, paddingBottom: (items.length - end) * ROW_HEIGHT }}>
          {rows}
        </div>
      )}
      {tab === 'assets' && (
        <div className="assets">
          <div className="assets-title">컴포넌트</div>
          {components.length === 0 && <p className="empty">프레임을 선택하고 ⌥⌘K로 컴포넌트를 만드세요</p>}
          {components.map((c) => (
            <button
              key={c.id}
              className={`asset ${asset?.id === c.id ? 'active' : ''}`}
              title="클릭하면 상세 정보, 더블클릭하면 바로 삽입"
              aria-expanded={asset?.id === c.id}
              onClick={(e) => setAsset(asset?.id === c.id ? null : { id: c.id, top: e.currentTarget.getBoundingClientRect().top })}
              onDoubleClick={() => {
                setAsset(null);
                onInsertInstance(c.id);
              }}
            >
              <Thumbnail doc={doc} componentId={c.id} size={28} />
              <span>{c.name ?? c.id}</span>
              {isComponentSet(c) ? <span className="muted">{(c.variants?.length ?? 0) + 1}개 베리언트</span> : null}
            </button>
          ))}
          {asset && components.some((c) => c.id === asset.id) && (
            <AssetPopover
              key={asset.id}
              doc={doc}
              main={components.find((c) => c.id === asset.id)!}
              top={asset.top}
              onClose={() => setAsset(null)}
              onInsert={(values) => {
                onInsertInstance(asset.id, values);
                setAsset(null);
              }}
            />
          )}
        </div>
      )}
    </aside>
  );
}
