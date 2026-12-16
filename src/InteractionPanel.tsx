import type { ReactNode } from 'react';
import { variantLabel, variantProps } from './components';
import { findNode, findPath } from './doc';
import type {
  Appear,
  DesignDoc,
  DesignNode,
  Hover,
  Interaction,
  Link,
  Loop,
  MotionValues,
  OverlayOptions,
  PageTransition,
  Pin,
  ScrollTransform,
  TextEffect,
  Ticker,
  Transition,
} from './doc';
import { AddButton, ColorField, NumberField, RemoveButton, Section } from './fields';
import { APPEAR_PRESETS, curvePreview, defaultTransition, EASE_NAMES, INTERACTION_TRIGGERS, PAGE_TRANSITIONS, presetValues } from './motion';
import { overlayFrames, sitePages } from './render';
import type { Store } from './useDesignDoc';

// ---- small controls ----

function Toggle({ label, on, onChange }: { label: string; on: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="prop-row">
      <span>{label}</span>
      <button role="switch" aria-checked={on} aria-label={label} className={`toggle ${on ? 'on' : ''}`} onClick={() => onChange(!on)} />
      <i />
    </div>
  );
}

function Choice<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as T)}>
      {options.map(([v, text]) => (
        <option key={v} value={v}>
          {text}
        </option>
      ))}
    </select>
  );
}

/** Drops keys set to undefined, so the JSON stays free of empty fields. */
function clean<T extends object>(o: T): T {
  return Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined)) as T;
}

function CurvePreview({ t }: { t: Transition | undefined }) {
  const points = curvePreview(t);
  const ys = points.map((p) => p[1]);
  const lo = Math.min(0, ...ys);
  const hi = Math.max(1, ...ys);
  const w = 56;
  const h = 32;
  const d = points.map(([x, y], i) => `${i ? 'L' : 'M'}${(x * w).toFixed(1)},${(h - 2 - ((y - lo) / (hi - lo)) * (h - 4)).toFixed(1)}`).join('');
  return (
    <svg className="curve" width={w} height={h} viewBox={`0 0 ${w} ${h}`} aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" strokeWidth={1.5} />
    </svg>
  );
}

const SPRING_PRESETS: [string, Transition][] = [
  ['기본', { type: 'spring', stiffness: 400, damping: 30, mass: 1 }],
  ['부드럽게', { type: 'spring', stiffness: 120, damping: 20, mass: 1 }],
  ['통통', { type: 'spring', stiffness: 300, damping: 10, mass: 1 }],
  ['느리게', { type: 'spring', stiffness: 60, damping: 12, mass: 1 }],
  ['시간 기반', { type: 'spring', duration: 400, bounce: 0.2 }],
];
const EASE_LABELS: Record<string, string> = { easeOut: 'Ease out', easeIn: 'Ease in', easeInOut: 'Ease in out', linear: 'Linear' };

/**
 * Picks a transition like Framer's: spring (physical or time-based) with presets, an ease curve, or instant, with a
 * small curve preview. With `inherit`, an empty value means the default described by that text.
 */
export function TransitionEditor({
  label,
  value,
  onChange,
  inherit,
}: {
  label: string;
  value: Transition | undefined;
  onChange: (t: Transition | undefined) => void;
  inherit?: string;
}) {
  const t = value;
  const kind = t?.type ?? (inherit ? '' : 'spring');
  const set = (change: Partial<Transition>) => onChange(clean({ ...(t ?? defaultTransition()), ...change } as Transition));
  const timeBased = t?.type === 'spring' && t.stiffness === undefined && t.damping === undefined && (t.duration !== undefined || t.bounce !== undefined);
  return (
    <div className="transition-editor">
      <div className="transition-head">
        <select
          aria-label={`${label} 전환`}
          value={kind}
          onChange={(e) => {
            const v = e.target.value;
            if (!v) onChange(undefined);
            else if (v === 'spring') onChange({ ...defaultTransition() });
            else if (v === 'ease') onChange({ type: 'ease', ease: 'easeOut', duration: 300 });
            else onChange({ type: 'instant' });
          }}
        >
          {inherit && <option value="">{inherit}</option>}
          <option value="spring">스프링</option>
          <option value="ease">이징</option>
          <option value="instant">즉시</option>
        </select>
        {t && <CurvePreview t={t} />}
      </div>
      {t?.type === 'spring' && (
        <>
          <select
            aria-label={`${label} 스프링 프리셋`}
            value={SPRING_PRESETS.findIndex(([, p]) => JSON.stringify(clean({ ...p, delay: t.delay })) === JSON.stringify(t))}
            onChange={(e) => {
              const p = SPRING_PRESETS[Number(e.target.value)];
              if (p) onChange(clean({ ...p[1], delay: t.delay }));
            }}
          >
            <option value={-1}>사용자 지정</option>
            {SPRING_PRESETS.map(([name], i) => (
              <option key={name} value={i}>
                {name}
              </option>
            ))}
          </select>
          {timeBased ? (
            <div className="row">
              <NumberField label="ms" aria={`${label} 시간`} value={t.duration ?? 400} min={0} step={10} onChange={(duration) => set({ duration })} />
              <NumberField
                label="튕김"
                aria={`${label} 튕김`}
                value={t.bounce ?? 0.2}
                min={0}
                step={0.05}
                onChange={(bounce) => set({ bounce: Math.min(1, bounce) })}
              />
            </div>
          ) : (
            <div className="row three">
              <NumberField label="강성" aria={`${label} 강성`} value={t.stiffness ?? 400} min={1} onChange={(stiffness) => set({ stiffness })} />
              <NumberField label="감쇠" aria={`${label} 감쇠`} value={t.damping ?? 30} min={0} onChange={(damping) => set({ damping })} />
              <NumberField label="질량" aria={`${label} 질량`} value={t.mass ?? 1} min={0.1} step={0.1} onChange={(mass) => set({ mass })} />
            </div>
          )}
        </>
      )}
      {t?.type === 'ease' && (
        <div className="row">
          <select
            aria-label={`${label} 곡선`}
            value={typeof t.ease === 'string' ? t.ease : 'custom'}
            onChange={(e) => set({ ease: e.target.value as Transition['ease'] })}
          >
            {EASE_NAMES.map((n) => (
              <option key={n} value={n}>
                {EASE_LABELS[n]}
              </option>
            ))}
            {Array.isArray(t.ease) && <option value="custom">[{t.ease.join(', ')}]</option>}
          </select>
          <NumberField label="ms" aria={`${label} 시간`} value={t.duration ?? 300} min={0} step={10} onChange={(duration) => set({ duration })} />
        </div>
      )}
      {t && <NumberField label="지연" aria={`${label} 지연`} value={t.delay ?? 0} min={0} step={10} onChange={(delay) => set({ delay: delay || undefined })} />}
    </div>
  );
}

const MOTION_FIELDS: [keyof MotionValues, string, number, number][] = [
  ['opacity', '투명', 1, 0.05],
  ['x', 'X', 0, 1],
  ['y', 'Y', 0, 1],
  ['scale', '확대', 1, 0.01],
  ['rotate', '회전', 0, 1],
];

/** Opacity, offset, scale, and rotation, as one look; values equal to the design are left out. */
function MotionFields({
  label,
  value,
  onChange,
  defaults = {},
}: {
  label: string;
  value: MotionValues | undefined;
  onChange: (v: MotionValues) => void;
  defaults?: MotionValues;
}) {
  const v = { ...defaults, ...value };
  const set = (key: keyof MotionValues, n: number) => onChange(clean({ ...value, [key]: n }));
  return (
    <div className="motion-grid">
      {MOTION_FIELDS.map(([key, short, rest, step]) => (
        <NumberField
          key={key}
          label={short}
          aria={`${label} ${short}`}
          value={v[key] ?? rest}
          step={step}
          min={key === 'opacity' || key === 'scale' ? 0 : undefined}
          onChange={(n) => set(key, key === 'opacity' ? Math.min(1, n) : n)}
        />
      ))}
    </div>
  );
}

function EffectEditor({ label, value, onChange }: { label: string; value: Hover; onChange: (h: Hover) => void }) {
  return (
    <>
      <MotionFields
        label={label}
        value={value}
        onChange={(m) => onChange(clean({ ...value, opacity: undefined, x: undefined, y: undefined, scale: undefined, rotate: undefined, ...m }))}
      />
      <ColorField
        label={`${label} 배경`}
        value={value.background ?? ''}
        onChange={(background) => onChange(clean({ ...value, background: background || undefined }))}
      />
      <input
        className="text-input"
        aria-label={`${label} 그림자`}
        placeholder="그림자 (예: 0px 8px 24px #00000040)"
        defaultValue={value.boxShadow ?? ''}
        key={value.boxShadow ?? ''}
        onBlur={(e) => onChange(clean({ ...value, boxShadow: e.target.value.trim() || undefined }))}
      />
      <TransitionEditor
        label={label}
        value={value.transition}
        inherit="기본 (0.2초 ease)"
        onChange={(transition) => onChange(clean({ ...value, transition }))}
      />
    </>
  );
}

// ---- variant interactions ----

const TRIGGER_LABELS: Record<Interaction['on'], string> = {
  tap: '탭',
  press: '누르는 동안',
  mouseEnter: '마우스 들어올 때',
  mouseLeave: '마우스 나갈 때',
  delay: '지연 후',
  inView: '화면에 보일 때',
  scroll: '스크롤 위치',
};

const refValue = (r: Interaction['to']) => (r === undefined ? '' : typeof r === 'string' ? `id:${r}` : JSON.stringify(r));
const parseRef = (v: string): Interaction['to'] => (!v ? undefined : v.startsWith('id:') ? v.slice(3) : JSON.parse(v));

function RefOptions({ main }: { main: DesignNode }) {
  return (
    <>
      {variantProps(main).flatMap((p) =>
        p.values!.map((v) => (
          <option key={`${p.id}/${v}`} value={JSON.stringify({ [p.name]: v })}>
            {p.name}={v}
          </option>
        )),
      )}
      <option value={'id:'} disabled>
        ── 고정 베리언트 ──
      </option>
      <option value={JSON.stringify({ ...main.values })}>{variantLabel(main, null)} (기본)</option>
      {(main.variants ?? []).map((v) => (
        <option key={v.id} value={`id:${v.id}`}>
          {variantLabel(main, v.id)}
        </option>
      ))}
    </>
  );
}

/**
 * The variant interactions of a main component or one instance: what triggers a change, from which variant, to which,
 * and how it animates.
 */
export function VariantInteractions({ doc, store, raw, main }: { doc: DesignDoc; store: Store; raw: DesignNode; main: DesignNode }) {
  const isInstance = raw.type === 'instance';
  const own = raw.interactions;
  const list = own ?? [];
  const overlays = overlayFrames(doc.nodes);
  const update = (fn: (n: DesignNode) => DesignNode) => {
    const current = store.get();
    const path = findPath(current.nodes, raw.id);
    if (!path) return;
    store.commit({ ...current, nodes: updateIn(current.nodes, raw.id, fn) });
  };
  const setList = (next: Interaction[] | undefined) =>
    update((n) => {
      const { interactions: _old, ...rest } = n;
      return next ? { ...rest, interactions: next } : rest;
    });
  const setAt = (i: number, change: Partial<Interaction>) => setList(list.map((ix, j) => (j === i ? clean({ ...ix, ...change }) : ix)));
  const firstOther = () => {
    const p = variantProps(main)[0];
    const now = main.values?.[p?.name ?? ''] ?? p?.values?.[0];
    const to = p?.values?.find((v) => v !== now);
    return p && to ? { [p.name]: to } : undefined;
  };
  return (
    <div className="ix-list">
      {isInstance && own === undefined && (
        <div className="prop-row">
          <span>컴포넌트 설정</span>
          <span className="muted">{(main.interactions ?? []).length ? `${main.interactions!.length}개 따름` : '없음'}</span>
          <button
            className="icon-btn"
            aria-label="이 인스턴스에서 따로 설정"
            title="이 인스턴스에서 따로 설정"
            onClick={() => setList(structuredClone(main.interactions ?? []))}
          >
            ✎
          </button>
        </div>
      )}
      {list.map((ix, i) => {
        const n = i + 1;
        const target = ix.overlay ? `overlay:${ix.overlay}` : refValue(ix.to);
        return (
          <div key={i} className="ix-item" role="group" aria-label={`인터랙션 ${n}`}>
            <div className="ix-head">
              <select
                aria-label={`인터랙션 ${n} 트리거`}
                value={ix.on}
                onChange={(e) => {
                  const on = e.target.value as Interaction['on'];
                  setAt(i, {
                    on,
                    delay: on === 'delay' ? (ix.delay ?? 1000) : undefined,
                    offset: on === 'scroll' ? (ix.offset ?? 200) : undefined,
                    overlay: on === 'tap' ? ix.overlay : undefined,
                    to: ix.to ?? firstOther(),
                  });
                }}
              >
                {INTERACTION_TRIGGERS.map((t) => (
                  <option key={t} value={t}>
                    {TRIGGER_LABELS[t]}
                  </option>
                ))}
              </select>
              <RemoveButton label={`인터랙션 ${n} 삭제`} onClick={() => setList(list.filter((_, j) => j !== i))} />
            </div>
            <div className="prop-row">
              <span>시작</span>
              <select aria-label={`인터랙션 ${n} 시작`} value={refValue(ix.from)} onChange={(e) => setAt(i, { from: parseRef(e.target.value) })}>
                <option value="">어느 베리언트든</option>
                <RefOptions main={main} />
              </select>
              <i />
            </div>
            <div className="prop-row">
              <span>대상</span>
              <select
                aria-label={`인터랙션 ${n} 대상`}
                value={target}
                onChange={(e) => {
                  const v = e.target.value;
                  if (v.startsWith('overlay:')) setAt(i, { overlay: v.slice(8), to: undefined });
                  else setAt(i, { to: parseRef(v), overlay: undefined });
                }}
              >
                <RefOptions main={main} />
                {ix.on === 'tap' &&
                  overlays.map((o) => (
                    <option key={o.id} value={`overlay:${o.id}`}>
                      오버레이: {o.name ?? o.id}
                    </option>
                  ))}
              </select>
              <i />
            </div>
            {ix.on === 'delay' && (
              <NumberField label="ms" aria={`인터랙션 ${n} 지연`} value={ix.delay ?? 1000} min={0} step={50} onChange={(delay) => setAt(i, { delay })} />
            )}
            {ix.on === 'scroll' && (
              <NumberField
                label="px"
                aria={`인터랙션 ${n} 스크롤 위치`}
                value={ix.offset ?? 200}
                min={0}
                step={10}
                onChange={(offset) => setAt(i, { offset })}
              />
            )}
            {ix.on === 'tap' && !ix.overlay && (
              <Toggle label="다시 탭하면 되돌리기" on={ix.toggle !== false} onChange={(v) => setAt(i, { toggle: v ? undefined : false })} />
            )}
            {ix.on === 'inView' && <Toggle label="벗어나면 되돌리기" on={ix.replay === true} onChange={(v) => setAt(i, { replay: v || undefined })} />}
            {!ix.overlay && (
              <TransitionEditor
                label={`인터랙션 ${n}`}
                value={ix.transition}
                inherit="베리언트 전환 따름"
                onChange={(transition) => setAt(i, { transition })}
              />
            )}
          </div>
        );
      })}
      <div className="row">
        <button className="wide-btn" onClick={() => setList([...list, { on: 'tap', to: firstOther() ?? (main.variants?.[0] ? main.variants[0].id : {}) }])}>
          + 인터랙션 추가
        </button>
        {isInstance && own !== undefined && (
          <button className="wide-btn" onClick={() => setList(undefined)}>
            컴포넌트 설정 따르기
          </button>
        )}
      </div>
      <div className="subtle-title">베리언트 전환</div>
      <TransitionEditor
        label="베리언트 전환"
        value={raw.transition}
        inherit={isInstance && main.transition ? '컴포넌트 설정 따름' : '기본 스프링'}
        onChange={(transition) =>
          update((n) => {
            const { transition: _old, ...rest } = n;
            return transition ? { ...rest, transition } : rest;
          })
        }
      />
    </div>
  );
}

function updateIn(nodes: DesignNode[], id: string, fn: (n: DesignNode) => DesignNode): DesignNode[] {
  return nodes.map((n) => (n.id === id ? fn(n) : n.children ? { ...n, children: updateIn(n.children, id, fn) } : n));
}

// ---- the 인터랙션 tab ----

const PRESET_LABELS: Record<(typeof APPEAR_PRESETS)[number], string> = {
  fade: '페이드',
  slideUp: '위로 슬라이드',
  slideDown: '아래로 슬라이드',
  slideLeft: '왼쪽으로 슬라이드',
  slideRight: '오른쪽으로 슬라이드',
  scale: '확대',
  flip: '뒤집기',
};
const PT_LABELS: Record<(typeof PAGE_TRANSITIONS)[number], string> = {
  none: '없음',
  fade: '페이드',
  slideLeft: '왼쪽으로 밀기',
  slideRight: '오른쪽으로 밀기',
  slideUp: '위로 올라오기',
  push: '밀어내기',
  scale: '확대',
};

interface TabProps {
  doc: DesignDoc;
  store: Store;
  node: DesignNode;
  rawNode: DesignNode | undefined;
  main: DesignNode | undefined;
  isPage: boolean;
  patch: (change: Partial<DesignNode>) => void;
  /** Extra sections from the caller, such as the hover variant picker. */
  children?: ReactNode;
}

export function InteractionTab({ doc, store, node, rawNode, main, isPage, patch, children }: TabProps) {
  const pageId = findPath(doc.nodes, rawNode?.id ?? node.id.split('::')[0])?.[0].id;
  const pages = sitePages(doc.nodes);
  const overlays = overlayFrames(doc.nodes);
  const topLevel = Boolean(rawNode && doc.nodes.some((n) => n.id === rawNode.id));
  const link = node.link;
  const setLink = (l: Link | undefined) => patch({ link: l && clean(l) });
  const linkKind = !link
    ? 'none'
    : link.close
      ? 'close'
      : link.overlay
        ? `overlay:${link.overlay}`
        : link.frame
          ? `frame:${link.frame}`
          : link.section !== undefined
            ? 'section'
            : 'url';
  const targetPage = link?.frame ? findNode(doc.nodes, link.frame) : pageId ? findNode(doc.nodes, pageId) : undefined;
  // Sections: layers with a scroll section name first, then the page's direct children.
  const sectionChoices = targetPage
    ? [...collect(targetPage).filter((n) => n.scrollSection), ...(targetPage.children ?? []).filter((n) => !n.scrollSection)]
    : [];
  const appear = node.appear;
  const patchAppear = (change: Partial<Appear>) => patch({ appear: clean({ trigger: 'load', ...appear, ...change } as Appear) });
  const overlay = rawNode?.overlay;
  const overlayOpts: OverlayOptions = typeof overlay === 'object' ? overlay : {};
  const setOverlay = (change: Partial<OverlayOptions>) =>
    patch({ overlay: Object.keys(clean({ ...overlayOpts, ...change })).length ? clean({ ...overlayOpts, ...change }) : true });

  return (
    <div>
      <Section title="링크">
        <select
          aria-label="링크 종류"
          value={linkKind}
          onChange={(e) => {
            const v = e.target.value;
            if (v === 'none') setLink(undefined);
            else if (v === 'url') setLink({ url: 'https://' });
            else if (v === 'close') setLink({ close: true });
            else if (v === 'section') setLink({ section: sectionChoices[0]?.id ?? '', smooth: true });
            else if (v.startsWith('overlay:')) setLink({ overlay: v.slice(8) });
            else setLink({ frame: v.slice(6) });
          }}
        >
          <option value="none">없음</option>
          <option value="url">외부 URL</option>
          <option value="section">이 페이지 섹션</option>
          {pages
            .filter((f) => f.id !== pageId)
            .map((f) => (
              <option key={f.id} value={`frame:${f.id}`}>
                {f.name ?? f.id}
              </option>
            ))}
          {overlays
            .filter((o) => o.id !== pageId)
            .map((o) => (
              <option key={o.id} value={`overlay:${o.id}`}>
                오버레이 열기: {o.name ?? o.id}
              </option>
            ))}
          <option value="close">오버레이 닫기</option>
        </select>
        {link?.url !== undefined && !link.frame && !link.overlay && !link.close && link.section === undefined && (
          <>
            <input
              className="text-input"
              aria-label="링크 URL"
              value={link.url}
              placeholder="https://, mailto:, tel:"
              onChange={(e) => setLink({ ...link, url: e.target.value })}
            />
            <Toggle
              label="새 탭에서 열기"
              on={link.newTab !== false && !/^(mailto|tel):/i.test(link.url)}
              onChange={(v) => setLink({ ...link, newTab: v ? undefined : false })}
            />
          </>
        )}
        {(link?.frame || link?.section !== undefined) && !link?.overlay && (
          <>
            <select
              aria-label="링크 섹션"
              value={link?.section ?? ''}
              onChange={(e) =>
                setLink({
                  ...link,
                  section: e.target.value || undefined,
                  ...(e.target.value ? { smooth: link?.smooth } : { smooth: undefined, offset: undefined }),
                })
              }
            >
              {link?.frame && <option value="">페이지 맨 위</option>}
              {sectionChoices.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.scrollSection ? `# ${s.scrollSection}` : (s.name ?? s.id)}
                </option>
              ))}
            </select>
            {link?.section && (
              <>
                <Toggle label="부드럽게 스크롤" on={link.smooth !== false} onChange={(v) => setLink({ ...link, smooth: v ? true : false })} />
                <NumberField
                  label="오프셋"
                  aria="스크롤 오프셋"
                  value={link.offset ?? 0}
                  step={1}
                  onChange={(offset) => setLink({ ...link, offset: offset || undefined })}
                />
              </>
            )}
          </>
        )}
      </Section>
      {node.type === 'frame' && !isPage && !topLevel && (
        <Section title="스크롤 섹션">
          <input
            className="text-input"
            aria-label="스크롤 섹션 이름"
            placeholder="이름 (URL #이름)"
            key={node.scrollSection ?? ''}
            defaultValue={node.scrollSection ?? ''}
            onBlur={(e) => {
              const v = e.target.value.trim().replace(/[\s"'<>#]+/g, '-');
              if (v !== (node.scrollSection ?? '')) patch({ scrollSection: v || undefined });
            }}
          />
        </Section>
      )}
      {topLevel && rawNode?.type === 'frame' && !rawNode.component && (
        <Section title="오버레이">
          <Toggle label="오버레이로 사용" on={Boolean(overlay)} onChange={(v) => patch({ overlay: v ? true : undefined })} />
          {overlay && (
            <>
              <Choice
                label="오버레이 위치"
                value={overlayOpts.placement ?? 'center'}
                options={[
                  ['center', '가운데'],
                  ['top', '위'],
                  ['bottom', '아래'],
                  ['left', '왼쪽'],
                  ['right', '오른쪽'],
                ]}
                onChange={(placement) => setOverlay({ placement: placement === 'center' ? undefined : placement })}
              />
              <ColorField label="배경막" value={overlayOpts.backdrop ?? 'rgba(0,0,0,0.5)'} onChange={(backdrop) => setOverlay({ backdrop })} />
              <Toggle
                label="배경 클릭 시 닫기"
                on={overlayOpts.closeOnBackdrop !== false}
                onChange={(v) => setOverlay({ closeOnBackdrop: v ? undefined : false })}
              />
              <Toggle label="Esc로 닫기" on={overlayOpts.closeOnEsc !== false} onChange={(v) => setOverlay({ closeOnEsc: v ? undefined : false })} />
            </>
          )}
        </Section>
      )}
      {isPage && !overlay && (
        <Section title="페이지 전환">
          <Choice
            label="페이지 전환"
            value={node.pageTransition?.type ?? ''}
            options={[
              ['', doc.pageTransition ? `사이트 기본 (${PT_LABELS[doc.pageTransition.type]})` : '없음'],
              ...PAGE_TRANSITIONS.map((t): [string, string] => [t, PT_LABELS[t]]),
            ]}
            onChange={(type) => patch({ pageTransition: type ? clean({ ...node.pageTransition, type } as PageTransition) : undefined })}
          />
          {node.pageTransition && node.pageTransition.type !== 'none' && (
            <TransitionEditor
              label="페이지 전환"
              value={node.pageTransition.transition}
              inherit="기본 (0.4초 ease)"
              onChange={(transition) => patch({ pageTransition: clean({ ...node.pageTransition!, transition }) })}
            />
          )}
          <Choice
            label="모션 줄이기"
            value={doc.reducedMotion ?? 'user'}
            options={[
              ['user', '방문자 설정 따름'],
              ['ignore', '항상 움직임'],
              ['always', '항상 줄이기'],
            ]}
            onChange={(v) => {
              const { reducedMotion: _old, ...rest } = store.get();
              store.commit(v === 'user' ? rest : { ...rest, reducedMotion: v });
            }}
          />
        </Section>
      )}
      {main && rawNode && (main.props ?? []).some((p) => p.type === 'variant') && (
        <Section title="베리언트 인터랙션">
          <VariantInteractions doc={doc} store={store} raw={rawNode} main={main} />
        </Section>
      )}
      {children}
      <Section
        title="호버"
        action={
          node.hover ? (
            <RemoveButton label="호버 제거" onClick={() => patch({ hover: undefined })} />
          ) : (
            <AddButton label="호버 추가" onClick={() => patch({ hover: { scale: 1.05 } })} />
          )
        }
      >
        {node.hover && <EffectEditor label="호버" value={node.hover} onChange={(hover) => patch({ hover })} />}
      </Section>
      <Section
        title="누르기"
        action={
          node.press ? (
            <RemoveButton label="누르기 제거" onClick={() => patch({ press: undefined })} />
          ) : (
            <AddButton label="누르기 추가" onClick={() => patch({ press: { scale: 0.95 } })} />
          )
        }
      >
        {node.press && <EffectEditor label="누르기" value={node.press} onChange={(press) => patch({ press })} />}
      </Section>
      <Section
        title="등장 애니메이션"
        action={
          appear ? (
            <RemoveButton label="등장 제거" onClick={() => patch({ appear: undefined })} />
          ) : (
            <AddButton label="등장 추가" onClick={() => patch({ appear: { trigger: 'load', preset: 'fade', transition: { ...defaultTransition() } } })} />
          )
        }
      >
        {appear && (
          <>
            <Choice
              label="등장 시점"
              value={appear.trigger === 'scroll' ? 'inView' : appear.trigger}
              options={[
                ['load', '페이지 열릴 때'],
                ['inView', '화면에 보일 때'],
                ['scrollDown', '아래로 스크롤하는 동안'],
                ['scrollUp', '위로 스크롤하는 동안'],
              ]}
              onChange={(trigger) => patchAppear({ trigger })}
            />
            <Choice
              label="등장 프리셋"
              value={appear.preset ?? ''}
              options={[['', '사용자 지정'], ...APPEAR_PRESETS.map((p): [string, string] => [p, PRESET_LABELS[p]])]}
              onChange={(preset) =>
                patch({
                  appear: clean({
                    trigger: appear.trigger,
                    preset: (preset || undefined) as Appear['preset'],
                    threshold: appear.threshold,
                    offset: appear.offset,
                    replay: appear.replay,
                    exit: appear.exit,
                    transition: appear.transition,
                    duration: appear.duration,
                    delay: appear.delay,
                  }),
                })
              }
            />
            <div className="subtle-title">{appear.trigger === 'scrollDown' || appear.trigger === 'scrollUp' ? '스크롤하는 동안의 모습' : '시작 모습'}</div>
            <MotionFields
              label="등장"
              value={pick(appear)}
              defaults={appear.preset ? presetValues()[appear.preset] : { opacity: 0 }}
              onChange={(m) =>
                patch({ appear: clean({ ...appear, opacity: undefined, x: undefined, y: undefined, scale: undefined, rotate: undefined, ...m }) })
              }
            />
            {(appear.trigger === 'inView' || appear.trigger === 'scroll') && (
              <>
                <div className="row">
                  <NumberField
                    label="보임"
                    aria="등장 임계값"
                    value={appear.threshold ?? 0.15}
                    min={0}
                    step={0.05}
                    onChange={(threshold) => patchAppear({ threshold: Math.min(1, threshold) })}
                  />
                  <NumberField
                    label="오프셋"
                    aria="등장 오프셋"
                    value={appear.offset ?? 0}
                    step={10}
                    onChange={(offset) => patchAppear({ offset: offset || undefined })}
                  />
                </div>
                <Toggle label="다시 재생" on={appear.replay === true} onChange={(v) => patchAppear({ replay: v || undefined })} />
              </>
            )}
            <TransitionEditor
              label="등장"
              value={appear.transition}
              inherit={`기본 (${appear.duration ?? 600}ms ease)`}
              onChange={(transition) => patchAppear({ transition })}
            />
          </>
        )}
      </Section>
      <Section
        title="반복"
        action={
          node.loop ? (
            <RemoveButton label="반복 제거" onClick={() => patch({ loop: undefined })} />
          ) : (
            <AddButton
              label="반복 추가"
              onClick={() => patch({ loop: { type: 'mirror', to: { y: -10 }, transition: { type: 'ease', ease: 'easeInOut', duration: 1000 } } })}
            />
          )
        }
      >
        {node.loop && (
          <>
            <Choice
              label="반복 방식"
              value={node.loop.type ?? 'loop'}
              options={[
                ['loop', '처음부터 반복'],
                ['mirror', '왕복'],
              ]}
              onChange={(type) => patch({ loop: { ...node.loop!, type } as Loop })}
            />
            <MotionFields label="반복 목표" value={node.loop.to} onChange={(to) => patch({ loop: { ...node.loop!, to } })} />
            <TransitionEditor
              label="반복"
              value={node.loop.transition}
              inherit="기본 (1초 ease)"
              onChange={(transition) => patch({ loop: clean({ ...node.loop!, transition }) })}
            />
          </>
        )}
      </Section>
      <Section
        title="스크롤 변형"
        action={
          node.scrollTransform ? (
            <RemoveButton label="스크롤 변형 제거" onClick={() => patch({ scrollTransform: undefined })} />
          ) : (
            <AddButton label="스크롤 변형 추가" onClick={() => patch({ scrollTransform: { trigger: 'layer', from: { opacity: 0 }, to: { opacity: 1 } } })} />
          )
        }
      >
        {node.scrollTransform &&
          (() => {
            const st = node.scrollTransform;
            const set = (change: Partial<ScrollTransform>) => patch({ scrollTransform: clean({ ...st, ...change }) });
            const isPageTrigger = st.trigger === 'page';
            return (
              <>
                <Choice
                  label="스크롤 기준"
                  value={st.trigger ?? 'layer'}
                  options={[
                    ['layer', '레이어가 화면을 지날 때'],
                    ['page', '페이지 스크롤 위치'],
                  ]}
                  onChange={(trigger) => set({ trigger, start: undefined, end: undefined })}
                />
                <div className="row">
                  <NumberField
                    label="시작"
                    aria="스크롤 변형 시작"
                    value={st.start ?? 0}
                    step={isPageTrigger ? 10 : 0.05}
                    onChange={(start) => set({ start })}
                  />
                  <NumberField
                    label="끝"
                    aria="스크롤 변형 끝"
                    value={st.end ?? (isPageTrigger ? 500 : 1)}
                    step={isPageTrigger ? 10 : 0.05}
                    onChange={(end) => set({ end })}
                  />
                </div>
                <div className="subtle-title">처음</div>
                <MotionFields label="스크롤 처음" value={st.from} onChange={(from) => set({ from })} />
                <div className="subtle-title">끝</div>
                <MotionFields label="스크롤 끝" value={st.to} onChange={(to) => set({ to })} />
              </>
            );
          })()}
      </Section>
      <Section
        title="스크롤 속도"
        action={
          node.scrollSpeed !== undefined ? (
            <RemoveButton label="스크롤 속도 제거" onClick={() => patch({ scrollSpeed: undefined })} />
          ) : (
            <AddButton label="스크롤 속도 추가" onClick={() => patch({ scrollSpeed: 0.8 })} />
          )
        }
      >
        {node.scrollSpeed !== undefined && (
          <NumberField label="배속" aria="스크롤 속도" value={node.scrollSpeed} step={0.05} onChange={(scrollSpeed) => patch({ scrollSpeed })} />
        )}
      </Section>
      {node.type === 'frame' && node.layout && (
        <Section
          title="티커"
          action={
            node.ticker ? (
              <RemoveButton label="티커 제거" onClick={() => patch({ ticker: undefined })} />
            ) : (
              <AddButton label="티커 추가" onClick={() => patch({ ticker: { speed: 60, direction: 'left' } })} />
            )
          }
        >
          {node.ticker &&
            (() => {
              const t = node.ticker;
              const set = (change: Partial<Ticker>) => patch({ ticker: clean({ ...t, ...change }) });
              return (
                <>
                  <Choice
                    label="티커 방향"
                    value={t.direction ?? 'left'}
                    options={[
                      ['left', '왼쪽으로'],
                      ['right', '오른쪽으로'],
                      ['up', '위로'],
                      ['down', '아래로'],
                    ]}
                    onChange={(direction) => set({ direction })}
                  />
                  <div className="row">
                    <NumberField label="px/s" aria="티커 속도" value={t.speed ?? 50} min={1} onChange={(speed) => set({ speed })} />
                    <NumberField
                      label="호버"
                      aria="티커 호버 속도"
                      value={t.hoverSpeed ?? t.speed ?? 50}
                      min={0}
                      onChange={(hoverSpeed) => set({ hoverSpeed })}
                    />
                  </div>
                </>
              );
            })()}
        </Section>
      )}
      {node.type === 'text' && (
        <Section
          title="텍스트 효과"
          action={
            node.textEffect ? (
              <RemoveButton label="텍스트 효과 제거" onClick={() => patch({ textEffect: undefined })} />
            ) : (
              <AddButton
                label="텍스트 효과 추가"
                onClick={() => patch({ textEffect: { split: 'word', stagger: 40, trigger: 'load', initial: { opacity: 0, y: 12 } } })}
              />
            )
          }
        >
          {node.textEffect &&
            (() => {
              const t = node.textEffect;
              const set = (change: Partial<TextEffect>) => patch({ textEffect: clean({ ...t, ...change }) });
              return (
                <>
                  <div className="row">
                    <Choice
                      label="텍스트 분할"
                      value={t.split ?? 'word'}
                      options={[
                        ['char', '글자'],
                        ['word', '단어'],
                        ['line', '줄'],
                      ]}
                      onChange={(split) => set({ split })}
                    />
                    <Choice
                      label="텍스트 시점"
                      value={t.trigger ?? 'load'}
                      options={[
                        ['load', '페이지 열릴 때'],
                        ['inView', '화면에 보일 때'],
                      ]}
                      onChange={(trigger) => set({ trigger })}
                    />
                  </div>
                  <NumberField label="간격 ms" aria="텍스트 간격" value={t.stagger ?? 40} min={0} step={5} onChange={(stagger) => set({ stagger })} />
                  <MotionFields label="텍스트 시작" value={t.initial ?? { opacity: 0, y: 12 }} onChange={(initial) => set({ initial })} />
                  <TransitionEditor label="텍스트" value={t.transition} inherit="기본 스프링" onChange={(transition) => set({ transition })} />
                </>
              );
            })()}
        </Section>
      )}
    </div>
  );
}

const pick = (a: Appear): MotionValues => clean({ opacity: a.opacity, x: a.x, y: a.y, scale: a.scale, rotate: a.rotate });

function collect(node: DesignNode): DesignNode[] {
  return (node.children ?? []).flatMap((c) => [c, ...collect(c)]);
}

const CORNERS: Record<string, [keyof Pin, keyof Pin]> = {
  'top-left': ['top', 'left'],
  'top-right': ['top', 'right'],
  'bottom-left': ['bottom', 'left'],
  'bottom-right': ['bottom', 'right'],
};
const SIDE_LABELS: Record<keyof Pin, string> = { top: '위', bottom: '아래', left: '왼쪽', right: '오른쪽' };

/** Framer's position: relative, absolute, fixed to the window, or sticky inside a stack, with the edges it is pinned to. */
export function PositionControls({ node, patch }: { node: DesignNode; patch: (change: Partial<DesignNode>) => void }) {
  const pin = node.pin ?? {};
  const pos = node.position;
  const sticky = pos === 'sticky';
  const corner = `${pin.bottom !== undefined && pin.top === undefined ? 'bottom' : 'top'}-${pin.right !== undefined && pin.left === undefined ? 'right' : 'left'}`;
  const sides: (keyof Pin)[] = sticky ? [pin.bottom !== undefined && pin.top === undefined ? 'bottom' : 'top'] : CORNERS[corner];
  const fallback = (side: keyof Pin) => (side === 'top' ? (sticky ? 0 : node.y) : side === 'left' ? node.x : 0);
  return (
    <>
      <select
        aria-label="위치 방식"
        value={pos ?? ''}
        onChange={(e) => {
          const v = e.target.value as DesignNode['position'] | '';
          if (!v || v === 'relative') patch({ position: v || undefined, pin: undefined });
          else patch({ position: v, pin: v === 'sticky' ? { top: 0 } : { top: node.y, left: node.x } });
        }}
      >
        <option value="">기본</option>
        <option value="relative">상대 (relative)</option>
        <option value="absolute">절대 (absolute)</option>
        <option value="fixed">화면 고정 (fixed)</option>
        <option value="sticky">스티키 (sticky)</option>
      </select>
      {pos && pos !== 'relative' && (
        <div className={sticky ? 'row' : 'row three'}>
          {sticky ? (
            <select aria-label="고정 기준" value={sides[0]} onChange={(e) => patch({ pin: { [e.target.value]: 0 } })}>
              <option value="top">위에 붙기</option>
              <option value="bottom">아래에 붙기</option>
            </select>
          ) : (
            <select
              aria-label="고정 기준"
              value={corner}
              onChange={(e) => {
                const [a, b] = CORNERS[e.target.value];
                patch({ pin: { [a]: a === 'top' ? node.y : 0, [b]: b === 'left' ? node.x : 0 } });
              }}
            >
              <option value="top-left">왼쪽 위</option>
              <option value="top-right">오른쪽 위</option>
              <option value="bottom-left">왼쪽 아래</option>
              <option value="bottom-right">오른쪽 아래</option>
            </select>
          )}
          {sides.map((side) => (
            <NumberField
              key={side}
              label={SIDE_LABELS[side]}
              aria={`고정 ${SIDE_LABELS[side]}`}
              value={pin[side] ?? fallback(side)}
              onChange={(v) => patch({ pin: { ...pin, [side]: v } })}
            />
          ))}
        </div>
      )}
    </>
  );
}
