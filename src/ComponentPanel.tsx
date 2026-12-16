import { useState } from 'react';
import type { ReactNode } from 'react';
import {
  addProp,
  bindableLayers,
  fill,
  isComponentSet,
  mainValues,
  matchVariant,
  moveValue,
  nestedInstance,
  propLabels,
  removeProp,
  renameProp,
  renameValue,
  setVariantValues,
  shownVariant,
  slotOf,
  valuesLabel,
  variantLabel,
  variantProps,
  wantedValues,
  withoutSlot,
} from './components';
import { findNode, findPath, insertNodes, layersOf, parentOf, PROP_TYPES, updateNodes } from './doc';
import type { ComponentProp, DesignDoc, DesignNode, NodeOverride, VariantValues } from './doc';
import { Icon } from './Icons';
import { collectComponents, detachInstance, editNodes, makeInstance, SEP } from './resolve';
import { Thumbnail } from './Thumbnail';
import type { Store } from './useDesignDoc';

export interface PanelCtx {
  doc: DesignDoc;
  store: Store;
  view: DesignNode[];
  context: string | null;
  setContext: (id: string | null) => void;
  setSelection: (ids: string[]) => void;
  pickedSet: string | null;
  /** Opens the 인터랙션 tab, where variant interactions are edited. */
  openInteractions?: () => void;
}

/** How many variant interactions apply, with a shortcut to the 인터랙션 tab. */
function InteractionSummary({ ctx, raw, main }: { ctx: PanelCtx; raw: DesignNode; main: DesignNode }) {
  if (!isComponentSet(main)) return null;
  const own = raw.interactions;
  const count = (own ?? main.interactions ?? []).length;
  const text = count ? `베리언트 인터랙션 ${count}개${raw.type === 'instance' && own === undefined ? ' (컴포넌트 설정)' : ''}` : '베리언트 인터랙션 없음';
  return (
    <div className="ix-summary">
      <span className="muted">{text}</span>
      <button className="wide-btn" onClick={() => ctx.openInteractions?.()}>
        인터랙션 편집
      </button>
    </div>
  );
}

const PROP_ICONS: Record<ComponentProp['type'], string> = { variant: '◈', text: 'T', boolean: '◐', swap: '◇', slot: '▣' };

type Result = { doc: DesignDoc; error?: string };

/** Commits a component edit, or shows why it was refused. */
function useApply(store: Store) {
  const [error, setError] = useState('');
  const apply = (r: Result) => {
    setError(r.error ?? '');
    if (!r.error && r.doc !== store.get()) store.commit(r.doc);
  };
  return { error, apply };
}

const updateRaw = (store: Store, id: string, fn: (n: DesignNode) => DesignNode) =>
  store.commit({ ...store.get(), nodes: updateNodes(store.get().nodes, [id], fn) });

/** An input that saves on blur or Enter, and resets when the stored value changes. */
function CommitInput({
  value,
  onCommit,
  label,
  list,
  className = 'bp-name',
}: {
  value: string;
  onCommit: (v: string) => void;
  label: string;
  list?: string;
  className?: string;
}) {
  return (
    <input
      key={value}
      aria-label={label}
      className={className}
      list={list}
      defaultValue={value}
      onBlur={(e) => {
        const v = e.target.value.trim();
        if (v && v !== value) onCommit(v);
        else e.target.value = value;
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
        if (e.key === 'Escape') {
          e.currentTarget.value = value;
          e.currentTarget.blur();
        }
      }}
    />
  );
}

/** The nearest main component that contains a layer, not counting the layer itself. */
export function ownerMain(doc: DesignDoc, id: string): DesignNode | undefined {
  return findPath(doc.nodes, id)
    ?.slice(0, -1)
    .reverse()
    .find((n) => n.component);
}

/** The "apply property" control Figma shows next to a layer's text, visibility, or instance: binds it, or shows the bound property. */
export function BindButton({ ctx, layerId, type, label }: { ctx: PanelCtx; layerId: string; type: ComponentProp['type']; label: string }) {
  const main = ownerMain(ctx.doc, layerId);
  if (!main) return null;
  const bound = main.props?.find((p) => p.type === type && p.layer === layerId);
  if (bound) {
    return (
      <span className="bound-chip" title={`${propLabels()[type]} 속성에 연결됨`}>
        <span>
          {PROP_ICONS[type]} {bound.name}
        </span>
        <button aria-label={`${bound.name} 속성 연결 해제`} onClick={() => ctx.store.commit(removeProp(ctx.store.get(), main.id, bound.id).doc)}>
          <Icon name="close" size={10} />
        </button>
      </span>
    );
  }
  return (
    <button className="bind-btn" aria-label={label} title={label} onClick={() => ctx.store.commit(addProp(ctx.store.get(), main.id, type, layerId).doc)}>
      ◇+
    </button>
  );
}

/** The main component's panel: properties like Figma's "속성 +", the current variant's values, and the description. */
export function MainSection({ ctx, main, node }: { ctx: PanelCtx; main: DesignNode; node: DesignNode }) {
  const { doc, store, context, setContext, setSelection, pickedSet } = ctx;
  const [menu, setMenu] = useState(false);
  const { error, apply } = useApply(store);
  const isSet = isComponentSet(main);
  const variantId = main.variants?.some((v) => v.id === context) ? context : null;
  const components = [...collectComponents(doc.nodes).values()].filter((c) => c.id !== main.id);
  const current = isSet ? fill(main, variantId ? main.variants!.find((v) => v.id === variantId)!.values : main.values) : {};
  const updateProps = (fn: (list: ComponentProp[]) => ComponentProp[]) => updateRaw(store, main.id, (n) => ({ ...n, props: fn(n.props ?? []) }));

  const addInstance = () => {
    const now = store.get();
    const parentId = parentOf(now.nodes, main.id)?.id ?? null;
    const instance = makeInstance(main, main.x + main.width + 40, main.y);
    store.commit({ ...now, nodes: insertNodes(now.nodes, parentId, [instance]) });
    setContext(null);
    setSelection([instance.id]);
  };

  const propDef = (p: ComponentProp) => (
    <div key={p.id} className="prop-block">
      <div className="prop-def">
        <span className="prop-icon" title={propLabels()[p.type]}>
          {PROP_ICONS[p.type]}
        </span>
        <CommitInput label="속성 이름" value={p.name} onCommit={(name) => apply(renameProp(store.get(), main.id, p.id, name))} />
        {p.type === 'variant' ? (
          <span className="muted">{p.values!.length}개 값</span>
        ) : (
          <select
            aria-label={`${p.name} 레이어`}
            value={p.layer}
            onChange={(e) => updateProps((list) => list.map((q) => (q.id === p.id ? { ...q, layer: e.target.value } : q)))}
          >
            {bindableLayers(main, p.type).map((l) => (
              <option key={l.id} value={l.id}>
                {l.name ?? l.id}
              </option>
            ))}
          </select>
        )}
        <button className="icon-btn" aria-label={`${p.name} 속성 삭제`} onClick={() => apply(removeProp(store.get(), main.id, p.id))}>
          <Icon name="minus" size={13} />
        </button>
      </div>
      {p.type === 'variant' && (
        <div className="prop-values">
          {p.values!.map((v, i) => (
            <div key={v} className="value-row">
              <CommitInput label={`${p.name} 값 ${i + 1}`} value={v} onCommit={(to) => apply(renameValue(store.get(), main.id, p.id, v, to))} />
              <button
                className="icon-btn"
                aria-label={`${v} 위로`}
                disabled={i === 0}
                onClick={() => store.commit(moveValue(store.get(), main.id, p.id, v, -1))}
              >
                ↑
              </button>
              <button
                className="icon-btn"
                aria-label={`${v} 아래로`}
                disabled={i === p.values!.length - 1}
                onClick={() => store.commit(moveValue(store.get(), main.id, p.id, v, 1))}
              >
                ↓
              </button>
            </div>
          ))}
        </div>
      )}
      {(p.type === 'swap' || p.type === 'slot') && components.length > 0 && (
        <div className="preferred" role="group" aria-label={`${p.name} 추천 컴포넌트`}>
          <span className="muted">추천</span>
          {components.map((c) => (
            <label key={c.id}>
              <input
                type="checkbox"
                aria-label={`${p.name} 추천 ${c.name ?? c.id}`}
                checked={Boolean(p.preferred?.includes(c.id))}
                onChange={(e) =>
                  updateProps((list) =>
                    list.map((q) => {
                      if (q.id !== p.id) return q;
                      const preferred = e.target.checked ? [...(q.preferred ?? []), c.id] : (q.preferred ?? []).filter((x) => x !== c.id);
                      const { preferred: _old, ...rest } = q;
                      return preferred.length ? { ...rest, preferred } : rest;
                    }),
                  )
                }
              />
              {c.name ?? c.id}
            </label>
          ))}
        </div>
      )}
    </div>
  );

  return (
    <section className="section">
      <header>
        <h3 className="with-icon">
          <Icon name="component" size={12} />
          <span>{pickedSet === main.id || !isSet ? (main.name ?? main.id) : variantLabel(main, variantId)}</span>
        </h3>
        <button className="icon-btn" aria-label="속성 추가" aria-haspopup="menu" aria-expanded={menu} title="속성 추가" onClick={() => setMenu(!menu)}>
          <Icon name="plus" size={13} />
        </button>
      </header>
      {menu && (
        <div className="menu" role="menu" aria-label="속성 종류">
          {PROP_TYPES.map((t) => (
            <button
              key={t}
              role="menuitem"
              disabled={t !== 'variant' && !bindableLayers(main, t).length}
              onClick={() => {
                setMenu(false);
                apply(addProp(store.get(), main.id, t));
              }}
            >
              <span className="prop-icon">{PROP_ICONS[t]}</span>
              {propLabels()[t]}
            </button>
          ))}
        </div>
      )}
      <textarea
        key={main.description ?? ''}
        aria-label="설명"
        className="text-input desc"
        placeholder="설명 추가"
        defaultValue={main.description ?? ''}
        onBlur={(e) =>
          e.target.value !== (main.description ?? '') &&
          updateRaw(store, main.id, (n) => {
            const { description: _old, ...rest } = n;
            return e.target.value.trim() ? { ...rest, description: e.target.value } : rest;
          })
        }
      />
      <button className="wide-btn" onClick={addInstance}>
        인스턴스 추가
      </button>
      <InteractionSummary ctx={ctx} raw={main} main={main} />
      {isSet && pickedSet !== main.id && node.component && (
        <div className="props" role="group" aria-label="현재 베리언트">
          <div className="subtle-title">현재 베리언트</div>
          {variantProps(main).map((p) => (
            <div key={p.id} className="prop-row">
              <span>{p.name}</span>
              <CommitInput
                className="text-input"
                label={p.name}
                list={`values-${p.id}`}
                value={current[p.name]}
                onCommit={(v) => apply(setVariantValues(store.get(), main.id, variantId, { [p.name]: v }))}
              />
              <datalist id={`values-${p.id}`}>
                {p.values!.map((v) => (
                  <option key={v} value={v} />
                ))}
              </datalist>
            </div>
          ))}
        </div>
      )}
      {error && (
        <p className="prop-warning" role="status">
          {error}
        </p>
      )}
      <div className="subtle-title">속성</div>
      {(main.props ?? []).length === 0 && <p className="muted">+로 베리언트, 텍스트, 불리언, 인스턴스 교체, 슬롯 속성을 추가하세요</p>}
      {(main.props ?? []).map(propDef)}
    </section>
  );
}

/** What swapping an instance to `to` keeps: its place, size, and slot content that fits a slot of `to`. */
function swapped(n: DesignNode, to: DesignNode): DesignNode {
  const { variant: _v, values: _x, hoverVariant: _h, interactions: _i, children, ...rest } = n;
  const slots = new Set((to.props ?? []).filter((p) => p.type === 'slot').map((p) => p.layer));
  const kept = (children ?? []).filter((c) => slots.has(slotOf(to, c)));
  return { ...rest, componentId: to.id, overrides: {}, ...(kept.length && { children: kept }) };
}

function SwapPopup({ ctx, current, onPick, onClose }: { ctx: PanelCtx; current?: string; onPick: (c: DesignNode) => void; onClose: () => void }) {
  const [q, setQ] = useState('');
  const list = [...collectComponents(ctx.doc.nodes).values()].filter((c) => (c.name ?? c.id).toLowerCase().includes(q.toLowerCase()));
  return (
    <div className="popover swap-popup" role="dialog" aria-label="인스턴스 교체">
      <div className="popover-head">
        <input
          autoFocus
          className="text-input"
          aria-label="컴포넌트 검색"
          placeholder="검색"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => e.key === 'Escape' && onClose()}
        />
        <button className="icon-btn" aria-label="닫기" onClick={onClose}>
          <Icon name="close" size={12} />
        </button>
      </div>
      <div className="muted popover-sub">이 파일에서</div>
      <div className="swap-list" role="listbox" aria-label="컴포넌트">
        {list.map((c) => (
          <button
            key={c.id}
            role="option"
            aria-selected={c.id === current}
            aria-label={c.name ?? c.id}
            className={c.id === current ? 'active' : ''}
            onClick={() => onPick(c)}
          >
            <Thumbnail doc={ctx.doc} componentId={c.id} size={36} />
            <span>
              {c.name ?? c.id}
              {c.description && <small className="muted">{c.description}</small>}
            </span>
          </button>
        ))}
        {!list.length && <p className="muted">일치하는 컴포넌트가 없습니다</p>}
      </div>
    </div>
  );
}

/** A property row; overridden values are marked and can be reset one at a time. */
function Row({ name, overridden, onReset, children }: { name: string; overridden: boolean; onReset: () => void; children: ReactNode }) {
  return (
    <div className={`prop-row ${overridden ? 'overridden' : ''}`}>
      <span title={overridden ? '이 인스턴스에서 바꾼 값' : undefined}>{name}</span>
      {children}
      {overridden ? (
        <button className="reset-btn" aria-label={`${name} 재설정`} title="재설정" onClick={onReset}>
          ↺
        </button>
      ) : (
        <i />
      )}
    </div>
  );
}

const sortPreferred = (all: DesignNode[], preferred?: string[]) =>
  [...all].sort((a, b) => Number(Boolean(preferred?.includes(b.id))) - Number(Boolean(preferred?.includes(a.id))));

/**
 * Controls for `main`'s properties on the instance `outer`. `path` is '' for the instance's own main, or the id of a
 * nested instance layer whose properties are exposed; its values are stored as overrides keyed by that layer.
 */
function PropRows({ ctx, outer, outerMain, path, main }: { ctx: PanelCtx; outer: DesignNode; outerMain: DesignNode; path: string; main: DesignNode }) {
  const { store, view, context, doc } = ctx;
  const all = [...collectComponents(doc.nodes).values()];
  const key = (layer: string) => (path ? `${path}${SEP}${layer}` : layer);
  const ov = (k: string): NodeOverride | undefined => outer.overrides?.[k];
  const setOverride = (k: string, change: NodeOverride) =>
    updateRaw(store, outer.id, (n) => ({ ...n, overrides: { ...n.overrides, [k]: { ...n.overrides?.[k], ...change } } }));
  const clearField = (k: string, field: keyof NodeOverride) =>
    updateRaw(store, outer.id, (n) => {
      const overrides = { ...n.overrides };
      const { [field]: _gone, ...rest } = overrides[k] ?? {};
      if (Object.keys(rest).length) overrides[k] = rest;
      else delete overrides[k];
      return { ...n, overrides };
    });
  const editLayer = (layer: string, fn: (n: DesignNode) => DesignNode, merge = false) =>
    store.commit(editNodes(store.get(), [`${outer.id}${SEP}${key(layer)}`], fn, context), { merge });

  // Variant choice: the instance's own `values`, or for an exposed nested instance the override on that layer.
  const nested = path ? nestedInstance(outerMain, path) : undefined;
  const base = nested ? wantedValues(main, nested) : mainValues(main);
  const wanted = nested ? fill(main, { ...base, ...ov(path)?.values }) : wantedValues(main, outer);
  const match = matchVariant(main, wanted);
  const setValues = (values: VariantValues) => {
    const changed = Object.fromEntries(Object.entries(values).filter(([k, v]) => v !== base[k]));
    if (nested) {
      if (Object.keys(changed).length) setOverride(path, { values: changed });
      else clearField(path, 'values');
      return;
    }
    updateRaw(store, outer.id, (n) => {
      const { variant: _v, values: _x, ...rest } = n;
      return Object.keys(changed).length ? { ...rest, values } : rest;
    });
  };

  return (
    <>
      {variantProps(main).map((p) => (
        <Row key={p.id} name={p.name} overridden={wanted[p.name] !== base[p.name]} onReset={() => setValues({ ...wanted, [p.name]: base[p.name] })}>
          <select aria-label={p.name} value={wanted[p.name]} onChange={(e) => setValues({ ...wanted, [p.name]: e.target.value })}>
            {p.values!.map((v) => (
              <option key={v} value={v}>
                {v}
              </option>
            ))}
          </select>
        </Row>
      ))}
      {!match.exact && (
        <p className="prop-warning" role="status">
          {valuesLabel(wanted)} 베리언트가 없어 {variantLabel(main, match.id)}를 표시합니다
        </p>
      )}
      {(main.props ?? []).map((p) => {
        if (p.type === 'variant' || !p.layer) return null;
        const k = key(p.layer);
        const layer = findNode(view, `${outer.id}${SEP}${k}`);
        if (p.type === 'text') {
          return (
            <Row key={p.id} name={p.name} overridden={ov(k)?.text !== undefined} onReset={() => clearField(k, 'text')}>
              <input
                className="text-input"
                aria-label={p.name}
                value={layer?.text ?? ''}
                onChange={(e) => editLayer(p.layer!, (n) => ({ ...n, text: e.target.value }), true)}
              />
            </Row>
          );
        }
        if (p.type === 'boolean') {
          return (
            <Row key={p.id} name={p.name} overridden={ov(k)?.hidden !== undefined} onReset={() => clearField(k, 'hidden')}>
              <button
                role="switch"
                aria-checked={!layer?.hidden}
                aria-label={p.name}
                className={`toggle ${layer?.hidden ? '' : 'on'}`}
                onClick={() => editLayer(p.layer!, (n) => ({ ...n, hidden: !n.hidden }))}
              />
            </Row>
          );
        }
        if (p.type === 'swap') {
          const own = nestedInstance(main, p.layer)?.componentId;
          const value = ov(k)?.componentId ?? own;
          return (
            <Row key={p.id} name={p.name} overridden={ov(k)?.componentId !== undefined} onReset={() => clearField(k, 'componentId')}>
              <select
                aria-label={p.name}
                value={value}
                onChange={(e) => (e.target.value === own ? clearField(k, 'componentId') : setOverride(k, { componentId: e.target.value }))}
              >
                {sortPreferred(
                  all.filter((c) => c.id !== main.id),
                  p.preferred,
                ).map((c) => (
                  <option key={c.id} value={c.id}>
                    {p.preferred?.includes(c.id) ? '★ ' : ''}
                    {c.name ?? c.id}
                  </option>
                ))}
              </select>
            </Row>
          );
        }
        if (path) return null; // Slots of nested instances are filled in their own instance.
        const content = (outer.children ?? []).filter((c) => slotOf(main, c) === p.layer);
        const add = (id: string) => {
          const comp = all.find((c) => c.id === id);
          if (!comp) return;
          const item = { ...makeInstance(comp, 0, 0), slot: p.layer };
          updateRaw(store, outer.id, (n) => ({ ...n, children: [...(n.children ?? []), item] }));
        };
        return (
          <div key={p.id} className="slot-prop">
            <Row name={p.name} overridden={content.length > 0} onReset={() => updateRaw(store, outer.id, (n) => withoutSlot(n, p.layer!, main))}>
              <select aria-label={`${p.name}에 추가`} value="" onChange={(e) => add(e.target.value)}>
                <option value="">{content.length ? `${content.length}개 · 추가…` : '기본 내용 · 추가…'}</option>
                {sortPreferred(
                  all.filter((c) => c.id !== main.id),
                  p.preferred,
                ).map((c) => (
                  <option key={c.id} value={c.id}>
                    {p.preferred?.includes(c.id) ? '★ ' : ''}
                    {c.name ?? c.id}
                  </option>
                ))}
              </select>
            </Row>
            {content.map((c) => (
              <div key={c.id} className="slot-item">
                <button
                  className="link"
                  onClick={() => {
                    ctx.setContext(null);
                    ctx.setSelection([c.id]);
                  }}
                >
                  <Icon name="instance" size={11} />
                  {c.name ?? c.id}
                </button>
                <button
                  className="icon-btn"
                  aria-label={`${c.name ?? c.id} 슬롯에서 제거`}
                  onClick={() =>
                    updateRaw(store, outer.id, ({ children, ...n }) => {
                      const left = (children ?? []).filter((x) => x.id !== c.id);
                      return left.length ? { ...n, children: left } : n;
                    })
                  }
                >
                  <Icon name="minus" size={12} />
                </button>
              </div>
            ))}
          </div>
        );
      })}
    </>
  );
}

/** Ids of the instances that a detach shortcut or menu acts on. */
export function detachAll(doc: DesignDoc, ids: string[]): { doc: DesignDoc; ids: string[] } {
  let current = doc;
  const out: string[] = [];
  for (const id of ids) {
    const r = detachInstance(current, id);
    current = r.doc;
    out.push(r.id);
  }
  return { doc: current, ids: out };
}

/** The instance panel, laid out like Figma's: component name with the swap picker, source, properties, and a ⋯ menu. */
export function InstanceSection({ ctx, raw, main }: { ctx: PanelCtx; raw: DesignNode; main: DesignNode | undefined }) {
  const { doc, store, setContext, setSelection } = ctx;
  const [popup, setPopup] = useState<'swap' | 'menu' | null>(null);
  const owner = ownerMain(doc, raw.id);
  const components = collectComponents(doc.nodes);
  const exposed = main ? layersOf(main).filter((l) => l.type === 'instance' && l.expose) : [];

  const goToMain = () => {
    if (!main) return;
    setContext(shownVariant(main, raw) ?? null);
    setSelection([main.id]);
  };
  const menuAction = (fn: () => void) => () => {
    setPopup(null);
    fn();
  };

  return (
    <section className="section instance-section">
      <header>
        <button
          className="instance-title"
          aria-label="인스턴스 교체"
          aria-haspopup="dialog"
          aria-expanded={popup === 'swap'}
          onClick={() => setPopup(popup === 'swap' ? null : 'swap')}
        >
          <Icon name="instance" size={12} />
          <span>{main?.name ?? '없는 컴포넌트'}</span>
          <span className="chev">⌄</span>
        </button>
        <button
          className="icon-btn"
          aria-label="인스턴스 메뉴"
          aria-haspopup="menu"
          aria-expanded={popup === 'menu'}
          onClick={() => setPopup(popup === 'menu' ? null : 'menu')}
        >
          ⋯
        </button>
      </header>
      {popup === 'swap' && (
        <SwapPopup
          ctx={ctx}
          current={raw.componentId}
          onClose={() => setPopup(null)}
          onPick={(c) => {
            setPopup(null);
            if (c.id !== raw.componentId) updateRaw(store, raw.id, (n) => swapped(n, c));
          }}
        />
      )}
      {popup === 'menu' && (
        <div className="menu" role="menu" aria-label="인스턴스 메뉴">
          <button
            role="menuitem"
            onClick={menuAction(() => {
              const r = detachAll(store.get(), [raw.id]);
              store.commit(r.doc);
              setSelection(r.ids);
            })}
          >
            인스턴스 분리<kbd>⌥⌘B</kbd>
          </button>
          <button role="menuitem" onClick={menuAction(() => updateRaw(store, raw.id, ({ children: _c, ...n }) => ({ ...n, overrides: {}, style: {} })))}>
            인스턴스 재설정
          </button>
          <button
            role="menuitem"
            disabled={raw.name === undefined || raw.name === main?.name}
            onClick={menuAction(() => updateRaw(store, raw.id, ({ name: _n, ...n }) => n))}
          >
            이름 재설정
          </button>
        </div>
      )}
      <div className="source-row">
        <span className="muted">이 파일에서{main?.description ? ` · ${main.description}` : ''}</span>
        <button className="icon-btn" aria-label="메인으로 이동" title="메인 컴포넌트로 이동" disabled={!main} onClick={goToMain}>
          <Icon name="component" size={12} />
        </button>
      </div>
      {main && ((main.props?.length ?? 0) > 0 || exposed.length > 0) && (
        <div className="props" role="group" aria-label="컴포넌트 속성">
          <PropRows ctx={ctx} outer={raw} outerMain={main} path="" main={main} />
          {exposed.map((l) => {
            const nestedMain = components.get(raw.overrides?.[l.id]?.componentId ?? l.componentId ?? '');
            if (!nestedMain || !nestedMain.props?.length) return null;
            return (
              <div key={l.id} className="nested-props" role="group" aria-label={`${l.name ?? l.id} 속성`}>
                <div className="nested-title">
                  <Icon name="instance" size={11} />
                  {l.name ?? l.id}
                </div>
                <PropRows ctx={ctx} outer={raw} outerMain={main} path={l.id} main={nestedMain} />
              </div>
            );
          })}
        </div>
      )}
      {main && <InteractionSummary ctx={ctx} raw={raw} main={main} />}
      {owner && (
        <div className="nested-controls">
          <div className="prop-row">
            <span>중첩 인스턴스 노출</span>
            <button
              role="switch"
              aria-checked={Boolean(raw.expose)}
              aria-label="중첩 인스턴스 노출"
              className={`toggle ${raw.expose ? 'on' : ''}`}
              onClick={() => updateRaw(store, raw.id, ({ expose, ...n }) => (expose ? n : { ...n, expose: true }))}
            />
            <i />
          </div>
          <div className="prop-row">
            <span>교체 속성</span>
            <BindButton ctx={ctx} layerId={raw.id} type="swap" label="인스턴스 교체 속성 적용" />
            <i />
          </div>
        </div>
      )}
    </section>
  );
}
