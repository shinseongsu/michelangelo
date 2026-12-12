import { useRef, useState } from 'react';
import { AddButton, ColorField, NumberField, RemoveButton, Section } from './fields';
import { InteractionTab, PositionControls } from './InteractionPanel';
import { MediaSection, SourceField } from './MediaPanel';
import { BindButton, InstanceSection, MainSection, ownerMain } from './ComponentPanel';
import type { PanelCtx } from './ComponentPanel';
import { isComponentSet, valuesLabel, variantLabel, variantProps } from './components';
import { findNode, findPath, newId, updateNodes } from './doc';
import type { Breakpoint, DesignDoc, DesignNode, Layout, Sizing } from './doc';
import { nodeElement } from './dom';
import { Icon } from './Icons';
import type { IconName } from './Icons';
import {
  BREAKPOINT_PRESETS,
  collectComponents,
  createComponent,
  editNodes,
  findContext,
  isComposite,
  isInContext,
  overrideOf,
  resetOverride,
  resolveView,
} from './resolve';
import type { Store } from './useDesignDoc';
import { styleColor, styleNumber, tokenRef } from './tokens';
import { LetterSpacingField } from './LetterSpacingField';
import { CodeButton, CodeSection } from './CodePanel';
import { ReviewSection } from './ReviewSection';
import { TokenPick, TokensSection } from './TokensPanel';
import { LayoutExtras } from './LayoutSection';
import { AccessSection } from './AccessSection';
import type { LayoutChange } from './LayoutSection';
import { SPACING_KEYS } from './layout';

function parseShadow(value: unknown) {
  const m = typeof value === 'string' ? value.match(/^(-?\d+)px (-?\d+)px (\d+)px (#[0-9a-f]{6})/i) : null;
  return m ? { x: +m[1], y: +m[2], blur: +m[3], color: m[4] } : { x: 0, y: 4, blur: 16, color: '#000000' };
}

function parseStroke(value: unknown) {
  const m = typeof value === 'string' ? value.match(/^(\d+)px solid (.+)$/) : null;
  return m ? { width: +m[1], color: m[2] } : { width: 1, color: '#000000' };
}

/** Sets or, for `undefined`, removes one stored field so the JSON stays free of empty keys. */
function withField<K extends keyof DesignNode>(node: DesignNode, key: K, value: DesignNode[K] | undefined): DesignNode {
  const next = { ...node };
  if (value === undefined) delete next[key];
  else next[key] = value;
  return next;
}

const DEFAULT_LAYOUT: Layout = { direction: 'column', gap: 16, padding: 16, align: 'start', justify: 'start' };
const CELLS: { align: Layout['align']; justify: Layout['justify'] }[] = (['start', 'center', 'end'] as const)
  .flatMap((v) => (['start', 'center', 'end'] as const).map((h) => ({ v, h })))
  .map(({ v, h }) => ({ align: v, justify: h }));
const FONTS = ['Inter', 'system-ui', 'Georgia', 'Menlo'];
const WEIGHTS = [300, 400, 500, 600, 700, 800];

interface Props {
  doc: DesignDoc;
  store: Store;
  selection: string[];
  zoom: number;
  context: string | null;
  setContext: (bp: string | null) => void;
  setSelection: (ids: string[]) => void;
  pickedSet: string | null;
}

export function DesignPanel({ doc, store, selection, zoom, context, setContext, setSelection, pickedSet }: Props) {
  const [tab, setTab] = useState<'design' | 'prototype'>('design');
  const panelRef = useRef<HTMLElement>(null);
  const view = resolveView(doc, context);
  const node = selection.length ? findNode(view, selection[0]) : undefined;

  const edit = (fn: (n: DesignNode) => DesignNode, merge = true) => store.commit(editNodes(store.get(), selection, fn, context), { merge });
  const patch = (change: Partial<DesignNode>) => edit((n) => ({ ...n, ...change }));
  const setStyle = (key: string, value: string | number | undefined) =>
    edit((n) => {
      const style = { ...n.style };
      if (value === undefined) delete style[key];
      else style[key] = value;
      return { ...n, style };
    });

  const parent = node ? findPath(view, node.id)?.at(-2) : undefined;
  const inFlow = Boolean(parent?.layout);
  const rawNode = node && !isComposite(node.id) ? findNode(doc.nodes, node.id) : undefined;
  // Generated frames (token palette, spec sheets) are drawn on the canvas but are not site pages, so they have no breakpoints.
  const isPage = Boolean(node && doc.nodes.some((n) => n.id === node.id && n.type === 'frame' && !n.generated) && !node.component);
  const pageId = node ? findPath(view, node.id)?.[0].id : undefined;
  const page = pageId ? doc.nodes.find((n) => n.id === pageId) : undefined;
  const active = findContext(doc.nodes, context);
  const inActive = Boolean(active && node && isInContext(doc, context, node.id));
  const override = node ? overrideOf(doc, node.id, context) : undefined;
  const componentMap = collectComponents(doc.nodes);
  const isInstance = Boolean(node && node.instanceOf !== undefined && !isComposite(node.id) && rawNode?.type === 'instance');
  // The main component behind the selection: itself, or the one an instance shows.
  const main = node?.component ? rawNode : isInstance ? componentMap.get(node!.instanceOf!) : undefined;

  const updateRaw = (id: string, fn: (n: DesignNode) => DesignNode) => store.commit({ ...store.get(), nodes: updateNodes(store.get().nodes, [id], fn) });
  const replaceSelection = (result: { doc: DesignDoc; id: string }) => {
    store.commit(result.doc);
    setSelection([result.id]);
  };
  const ctx: PanelCtx = { doc, store, view, context, setContext, setSelection, pickedSet, openInteractions: () => setTab('prototype') };
  // Layers inside a main component can be bound to its properties, as from Figma's layer controls.
  const owner = rawNode && rawNode.type !== 'instance' ? ownerMain(doc, rawNode.id) : undefined;

  const setBreakpoints = (fn: (list: Breakpoint[]) => Breakpoint[]) => {
    if (!page) return;
    const current = store.get();
    store.commit({
      ...current,
      nodes: updateNodes(current.nodes, [page.id], (p) => ({ ...p, breakpoints: fn(p.breakpoints ?? []).sort((a, b) => b.width - a.width) })),
    });
  };

  const align = (mode: IconName) => {
    const current = store.get();
    const items = selection.map((id) => findNode(resolveView(current, context), id)).filter((n): n is DesignNode => Boolean(n));
    if (items.length < 2) return;
    const left = Math.min(...items.map((n) => n.x));
    const top = Math.min(...items.map((n) => n.y));
    const right = Math.max(...items.map((n) => n.x + n.width));
    const bottom = Math.max(...items.map((n) => n.y + n.height));
    store.commit(
      editNodes(
        current,
        selection,
        (n) => {
          switch (mode) {
            case 'alignLeft':
              return { ...n, x: left };
            case 'alignCenterH':
              return { ...n, x: Math.round((left + right - n.width) / 2) };
            case 'alignRight':
              return { ...n, x: right - n.width };
            case 'alignTop':
              return { ...n, y: top };
            case 'alignCenterV':
              return { ...n, y: Math.round((top + bottom - n.height) / 2) };
            case 'alignBottom':
              return { ...n, y: bottom - n.height };
            default:
              return n;
          }
        },
        context,
      ),
    );
  };

  const addLayout = () => {
    if (!node) return;
    // Sorting children changes the shared layer order; breakpoints and instances only switch the stack on.
    edit((n) => ({ ...n, layout: DEFAULT_LAYOUT, children: n.children && [...n.children].sort((a, b) => a.y - b.y || a.x - b.x) }), false);
  };

  /** Keeps children where they are on screen when a stack turns back into free positioning. */
  const removeLayout = () => {
    if (!node) return;
    const el = nodeElement(document, node.id, context);
    if (!el) return;
    const box = el.getBoundingClientRect();
    let next = editNodes(store.get(), [node.id], ({ layout: _removed, ...n }) => n, context);
    for (const child of node.children ?? []) {
      const r = nodeElement(document, child.id, context)?.getBoundingClientRect();
      if (!r) continue;
      next = editNodes(
        next,
        [child.id],
        (c) => ({
          ...c,
          x: Math.round((r.left - box.left) / zoom),
          y: Math.round((r.top - box.top) / zoom),
          width: Math.round(r.width / zoom),
          height: Math.round(r.height / zoom),
          widthMode: 'fixed' as Sizing,
          heightMode: 'fixed' as Sizing,
        }),
        context,
      );
    }
    store.commit(next);
  };

  /** Changing a gap or padding number detaches a design value bound to it in `style`; `undefined` removes a field. */
  const patchLayout = (change: LayoutChange) =>
    node?.layout &&
    edit((n) => {
      const layout = { ...node.layout!, ...change } as Layout;
      for (const key of Object.keys(change) as (keyof Layout)[]) if (change[key] === undefined) delete layout[key];
      const bound = SPACING_KEYS.filter((k) => k in change && tokenRef(n.style?.[k]));
      if (!bound.length) return { ...n, layout };
      const style = { ...n.style };
      bound.forEach((k) => delete style[k]);
      return { ...n, layout, style };
    });

  const sizingSelect = (axis: 'widthMode' | 'heightMode') => (
    <select
      aria-label={axis === 'widthMode' ? '너비 방식' : '높이 방식'}
      value={node?.[axis] ?? 'fixed'}
      onChange={(e) => patch({ [axis]: e.target.value as Sizing })}
    >
      <option value="fixed">Fixed</option>
      {(node?.layout || node?.type === 'text') && <option value="hug">Hug</option>}
      {inFlow && <option value="fill">Fill</option>}
    </select>
  );

  const style = node?.style ?? {};
  const shadow = parseShadow(style.boxShadow);
  const stroke = parseStroke(style.border);
  const fillKey = node?.type === 'text' ? 'color' : 'background';
  const fill = style[fillKey];

  return (
    <aside className="panel right" ref={panelRef}>
      <div className="tabs" role="tablist">
        <button role="tab" aria-selected={tab === 'design'} className={tab === 'design' ? 'active' : ''} onClick={() => setTab('design')}>
          디자인
        </button>
        <button role="tab" aria-selected={tab === 'prototype'} className={tab === 'prototype' ? 'active' : ''} onClick={() => setTab('prototype')}>
          인터랙션
        </button>
      </div>
      {!node && <p className="empty">요소를 선택하면 속성이 표시됩니다</p>}
      {!node && tab === 'design' && <TokensSection doc={doc} store={store} />}
      {node && (inActive || isComposite(node.id)) && (
        <div className={`context-banner ${!inActive ? 'instance' : active!.kind === 'variant' ? 'variant' : ''}`}>
          <span>
            {!inActive
              ? '이 인스턴스에만 적용되는 변경입니다'
              : active!.kind === 'variant'
                ? `${variantLabel(active!.owner, active!.entry.id)} 베리언트에만 적용되는 변경입니다`
                : `${(active!.entry as Breakpoint).name}에서 바꾼 값은 ${(active!.entry as Breakpoint).name}에만 적용됩니다`}
          </span>
          {override && <button onClick={() => store.commit(resetOverride(store.get(), node.id, context))}>초기화</button>}
        </div>
      )}
      {node && tab === 'design' && (
        <div>
          {node.component && main && <MainSection ctx={ctx} main={main} node={node} />}
          {node.component && main && <CodeSection main={main} store={store} />}
          {isInstance && rawNode && <InstanceSection ctx={ctx} raw={rawNode} main={main} />}
          {isPage && rawNode && rawNode.type === 'frame' && <ReviewSection frame={rawNode} store={store} />}
          {!node.component && !isInstance && rawNode && rawNode.type !== 'instance' && !isPage && (
            <Section title="컴포넌트">
              <button className="wide-btn" onClick={() => replaceSelection(createComponent(store.get(), node.id))}>
                컴포넌트 만들기 (⌥⌘K)
              </button>
              {owner && node.type === 'frame' && (
                <div className="prop-row">
                  <span>슬롯</span>
                  <BindButton ctx={ctx} layerId={node.id} type="slot" label="슬롯으로 만들기" />
                  <i />
                </div>
              )}
            </Section>
          )}
          {isPage && page && (
            <Section title="브레이크포인트">
              <div className="bp-row primary">
                <Icon name="monitor" size={13} />
                <span>기본</span>
                <span className="muted">{page.width}</span>
              </div>
              {(page.breakpoints ?? []).map((bp) => (
                <div key={bp.id} className={`bp-row ${context === bp.id ? 'active' : ''}`}>
                  <input
                    aria-label="브레이크포인트 이름"
                    className="bp-name"
                    defaultValue={bp.name}
                    onBlur={(e) => setBreakpoints((list) => list.map((b) => (b.id === bp.id ? { ...b, name: e.target.value || b.name } : b)))}
                  />
                  <NumberField
                    label="W"
                    value={bp.width}
                    min={100}
                    onChange={(width) => setBreakpoints((list) => list.map((b) => (b.id === bp.id ? { ...b, width } : b)))}
                  />
                  <button
                    className="icon-btn"
                    aria-label={`${bp.name} 편집`}
                    onClick={() => {
                      setContext(bp.id);
                      setSelection([page.id]);
                    }}
                  >
                    <Icon name="arrowRight" size={13} />
                  </button>
                  <button
                    className="icon-btn"
                    aria-label={`${bp.name} 삭제`}
                    onClick={() => {
                      if (context === bp.id) setContext(null);
                      setBreakpoints((list) => list.filter((b) => b.id !== bp.id));
                    }}
                  >
                    <Icon name="minus" size={13} />
                  </button>
                </div>
              ))}
              <div className="row">
                {BREAKPOINT_PRESETS.filter((p) => !(page.breakpoints ?? []).some((b) => b.width === p.width)).map((p) => (
                  <button
                    key={p.name}
                    className="wide-btn"
                    onClick={() => setBreakpoints((list) => [...list, { id: newId('bp'), name: p.name, width: p.width, overrides: {} }])}
                  >
                    + {p.name} {p.width}
                  </button>
                ))}
              </div>
            </Section>
          )}
          <div className="align-row">
            {(['alignLeft', 'alignCenterH', 'alignRight', 'alignTop', 'alignCenterV', 'alignBottom'] as const).map((m) => (
              <button key={m} className="icon-btn" aria-label={m} disabled={selection.length < 2} onClick={() => align(m)}>
                <Icon name={m} />
              </button>
            ))}
          </div>
          <Section title="위치" action={!node.component ? <CodeButton nodeId={rawNode?.id ?? node.id.split('::')[0]} store={store} /> : undefined}>
            <div className="row">
              <NumberField label="X" value={node.x} onChange={(x) => patch({ x })} />
              <NumberField label="Y" value={node.y} onChange={(y) => patch({ y })} />
            </div>
            {!isPage && <PositionControls node={node} patch={patch} />}
          </Section>
          <Section title="크기">
            <div className="row">
              <NumberField label="W" value={node.width} min={1} onChange={(width) => patch({ width })} />
              <NumberField label="H" value={node.height} min={1} onChange={(height) => patch({ height })} />
            </div>
            <div className="row">
              {sizingSelect('widthMode')}
              {sizingSelect('heightMode')}
            </div>
          </Section>
          {owner && (
            <Section title="레이어">
              <div className="prop-row">
                <span>표시</span>
                <button
                  role="switch"
                  aria-checked={!node.hidden}
                  aria-label="레이어 표시"
                  className={`toggle ${node.hidden ? '' : 'on'}`}
                  onClick={() => patch({ hidden: !node.hidden })}
                />
                <BindButton ctx={ctx} layerId={node.id} type="boolean" label="불리언 속성 적용" />
              </div>
            </Section>
          )}
          {node.type === 'frame' && (
            <Section
              title="오토 레이아웃"
              action={
                node.layout ? <RemoveButton label="오토 레이아웃 제거" onClick={removeLayout} /> : <AddButton label="오토 레이아웃 추가" onClick={addLayout} />
              }
            >
              {node.layout && (
                <>
                  <div className="row">
                    <div className="segmented">
                      <button aria-label="가로" className={node.layout.direction === 'row' ? 'active' : ''} onClick={() => patchLayout({ direction: 'row' })}>
                        <Icon name="arrowRight" size={14} />
                      </button>
                      <button
                        aria-label="세로"
                        className={node.layout.direction === 'column' ? 'active' : ''}
                        onClick={() => patchLayout({ direction: 'column' })}
                      >
                        <Icon name="arrowDown" size={14} />
                      </button>
                      <button aria-label="격자" className={node.layout.direction === 'grid' ? 'active' : ''} onClick={() => patchLayout({ direction: 'grid' })}>
                        <Icon name="grid" size={14} />
                      </button>
                    </div>
                    <select
                      aria-label="배치 간격"
                      value={node.layout.justify === 'between' ? 'between' : 'packed'}
                      onChange={(e) => patchLayout({ justify: e.target.value === 'between' ? 'between' : 'start' })}
                    >
                      <option value="packed">Packed</option>
                      <option value="between">Space between</option>
                    </select>
                  </div>
                  <div className="row">
                    <div className="align-grid">
                      {CELLS.map((cell, i) => {
                        const isRow = node.layout!.direction !== 'column';
                        const a = isRow ? cell.align : cell.justify;
                        const j = isRow ? cell.justify : cell.align;
                        const active = node.layout!.align === a && node.layout!.justify === j;
                        return (
                          <button
                            key={i}
                            aria-label={`정렬 ${i + 1}`}
                            className={active ? 'active' : ''}
                            onClick={() => patchLayout({ align: a as Layout['align'], justify: j })}
                          />
                        );
                      })}
                    </div>
                    <div className="stack">
                      <NumberField label="간격" value={styleNumber(doc, style.gap, node.layout.gap)} min={0} onChange={(gap) => patchLayout({ gap })} />
                      <NumberField
                        label="여백"
                        value={styleNumber(doc, style.padding, node.layout.padding)}
                        min={0}
                        onChange={(padding) => patchLayout({ padding })}
                      />
                    </div>
                  </div>
                  <div className="row">
                    <TokenPick
                      doc={doc}
                      kind="number"
                      label="간격"
                      value={style.gap}
                      onChange={(v) => (typeof v === 'number' ? patchLayout({ gap: v }) : setStyle('gap', v))}
                    />
                    <TokenPick
                      doc={doc}
                      kind="number"
                      label="여백"
                      value={style.padding}
                      onChange={(v) => (typeof v === 'number' ? patchLayout({ padding: v }) : setStyle('padding', v))}
                    />
                  </div>
                  <LayoutExtras doc={doc} layout={node.layout} style={style} patchLayout={patchLayout} />
                </>
              )}
            </Section>
          )}
          <Section title="모양">
            <div className="row">
              <NumberField label="투명" value={Number(style.opacity ?? 1)} min={0} step={0.01} onChange={(v) => setStyle('opacity', Math.min(1, v))} />
              {node.type !== 'ellipse' && node.type !== 'text' && (
                <NumberField label="모서리" value={styleNumber(doc, style.borderRadius, 0)} min={0} onChange={(v) => setStyle('borderRadius', v)} />
              )}
            </div>
            {node.type !== 'ellipse' && node.type !== 'text' && (
              <TokenPick doc={doc} kind="number" label="모서리" value={style.borderRadius} onChange={(v) => setStyle('borderRadius', v)} />
            )}
          </Section>
          {node.type === 'text' && (
            <Section title="타이포그래피" action={owner ? <BindButton ctx={ctx} layerId={node.id} type="text" label="속성 적용" /> : undefined}>
              <select aria-label="글꼴" value={String(style.fontFamily ?? 'Inter')} onChange={(e) => setStyle('fontFamily', e.target.value)}>
                {FONTS.map((f) => (
                  <option key={f}>{f}</option>
                ))}
              </select>
              <div className="row">
                <select aria-label="굵기" value={String(style.fontWeight ?? 400)} onChange={(e) => setStyle('fontWeight', Number(e.target.value))}>
                  {WEIGHTS.map((w) => (
                    <option key={w}>{w}</option>
                  ))}
                </select>
                <NumberField label="크기" value={styleNumber(doc, style.fontSize, 16)} min={1} onChange={(v) => setStyle('fontSize', v)} />
              </div>
              <div className="row">
                <NumberField label="행간" value={Number(style.lineHeight ?? 1.2)} min={0.5} step={0.05} onChange={(v) => setStyle('lineHeight', v)} />
                <LetterSpacingField value={style.letterSpacing} onChange={(v) => setStyle('letterSpacing', v)} />
              </div>
              <div className="segmented wide">
                {(['left', 'center', 'right'] as const).map((a) => (
                  <button key={a} className={(style.textAlign ?? 'left') === a ? 'active' : ''} onClick={() => setStyle('textAlign', a)}>
                    {a === 'left' ? '왼쪽' : a === 'center' ? '가운데' : '오른쪽'}
                  </button>
                ))}
              </div>
            </Section>
          )}
          {node.type === 'image' && (
            <Section title="이미지">
              <SourceField node={node} onChange={(src) => patch({ src })} />
            </Section>
          )}
          <MediaSection node={node} patch={patch} />
          {node.type !== 'image' && (
            <Section
              title="채우기"
              action={
                fill === undefined ? (
                  <AddButton label="채우기 추가" onClick={() => setStyle(fillKey, '#d9d9d9')} />
                ) : (
                  <RemoveButton label="채우기 제거" onClick={() => setStyle(fillKey, undefined)} />
                )
              }
            >
              {fill !== undefined && <ColorField label="채우기" value={String(fill)} swatch={styleColor(doc, fill)} onChange={(v) => setStyle(fillKey, v)} />}
              {fill !== undefined && <TokenPick doc={doc} kind="color" label="채우기" value={fill} onChange={(v) => setStyle(fillKey, v)} />}
            </Section>
          )}
          <Section
            title="테두리"
            action={
              style.border === undefined ? (
                <AddButton label="테두리 추가" onClick={() => setStyle('border', '1px solid #000000')} />
              ) : (
                <RemoveButton label="테두리 제거" onClick={() => setStyle('border', undefined)} />
              )
            }
          >
            {style.border !== undefined && (
              <div className="row">
                <ColorField
                  label="테두리 색"
                  value={stroke.color}
                  swatch={styleColor(doc, stroke.color)}
                  onChange={(v) => setStyle('border', `${stroke.width}px solid ${v}`)}
                />
                <NumberField label="두께" value={stroke.width} min={0} onChange={(v) => setStyle('border', `${v}px solid ${stroke.color}`)} />
              </div>
            )}
            {style.border !== undefined && (
              <TokenPick doc={doc} kind="color" label="테두리 색" value={stroke.color} onChange={(v) => setStyle('border', `${stroke.width}px solid ${v}`)} />
            )}
          </Section>
          <Section
            title="그림자"
            action={
              style.boxShadow === undefined ? (
                <AddButton label="그림자 추가" onClick={() => setStyle('boxShadow', '0px 4px 16px #000000')} />
              ) : (
                <RemoveButton label="그림자 제거" onClick={() => setStyle('boxShadow', undefined)} />
              )
            }
          >
            {style.boxShadow !== undefined && (
              <>
                <div className="row">
                  <NumberField label="X" value={shadow.x} onChange={(x) => setStyle('boxShadow', `${x}px ${shadow.y}px ${shadow.blur}px ${shadow.color}`)} />
                  <NumberField label="Y" value={shadow.y} onChange={(y) => setStyle('boxShadow', `${shadow.x}px ${y}px ${shadow.blur}px ${shadow.color}`)} />
                </div>
                <div className="row">
                  <NumberField
                    label="흐림"
                    value={shadow.blur}
                    min={0}
                    onChange={(blur) => setStyle('boxShadow', `${shadow.x}px ${shadow.y}px ${blur}px ${shadow.color}`)}
                  />
                  <ColorField
                    label="그림자 색"
                    value={shadow.color}
                    onChange={(color) => setStyle('boxShadow', `${shadow.x}px ${shadow.y}px ${shadow.blur}px ${color}`)}
                  />
                </div>
              </>
            )}
          </Section>
          {rawNode && <AccessSection raw={rawNode} store={store} />}
        </div>
      )}
      {node && tab === 'prototype' && (
        <InteractionTab doc={doc} store={store} node={node} rawNode={rawNode} main={main} isPage={isPage || Boolean(rawNode?.overlay)} patch={patch}>
          {(node.component || isInstance) && rawNode && main && isComponentSet(main) && (
            <Section title="호버 시 베리언트">
              <select
                aria-label="호버 시 베리언트"
                value={
                  typeof rawNode.hoverVariant === 'string' ? `id:${rawNode.hoverVariant}` : rawNode.hoverVariant ? JSON.stringify(rawNode.hoverVariant) : ''
                }
                onChange={(e) =>
                  updateRaw(rawNode.id, (n) => {
                    const v = e.target.value;
                    return withField(n, 'hoverVariant', !v ? undefined : v.startsWith('id:') ? v.slice(3) : JSON.parse(v));
                  })
                }
              >
                <option value="">
                  {isInstance
                    ? `컴포넌트 설정 따름 (${main.hoverVariant === undefined ? '없음' : typeof main.hoverVariant === 'string' ? variantLabel(main, main.hoverVariant) : valuesLabel(main.hoverVariant)})`
                    : '없음'}
                </option>
                {variantProps(main).flatMap((p) =>
                  p.values!.map((v) => (
                    <option key={`${p.id}/${v}`} value={JSON.stringify({ [p.name]: v })}>
                      {p.name}={v}
                    </option>
                  )),
                )}
                {(main.variants ?? []).map((v) => (
                  <option key={v.id} value={`id:${v.id}`}>
                    {variantLabel(main, v.id)} (고정)
                  </option>
                ))}
              </select>
            </Section>
          )}
        </InteractionTab>
      )}
    </aside>
  );
}
