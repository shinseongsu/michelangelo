import type { Appear, DesignNode, Ease, MotionValues, Transition } from './doc';

export const MOTION_KEYS = ['opacity', 'x', 'y', 'scale', 'rotate', 'rotateX', 'rotateY', 'skew'] as const;
export const APPEAR_TRIGGERS = ['load', 'inView', 'scroll', 'scrollDown', 'scrollUp'] as const;
export const APPEAR_PRESETS = ['fade', 'slideUp', 'slideDown', 'slideLeft', 'slideRight', 'scale', 'flip'] as const;
export const PAGE_TRANSITIONS = ['none', 'fade', 'slideLeft', 'slideRight', 'slideUp', 'push', 'scale'] as const;
export const INTERACTION_TRIGGERS = ['tap', 'press', 'mouseEnter', 'mouseLeave', 'delay', 'inView', 'scroll'] as const;

/** Framer's default: a spring. */
export const DEFAULT_TRANSITION: Transition = { type: 'spring', stiffness: 400, damping: 30, mass: 1 };

/**
 * A transition ready for CSS and the Web Animations API. `easing` works everywhere; `linear` is the exact
 * spring curve for browsers that support CSS `linear()`. `css` replaces the whole value (legacy defaults).
 */
export interface Timing {
  duration: number;
  delay: number;
  easing: string;
  linear?: string;
  css?: string;
}

const EASES: Record<Exclude<Ease, number[]>, [number, number, number, number]> = {
  linear: [0, 0, 1, 1],
  easeIn: [0.42, 0, 1, 1],
  easeOut: [0, 0, 0.58, 1],
  easeInOut: [0.42, 0, 0.58, 1],
};
export const EASE_NAMES = Object.keys(EASES) as (keyof typeof EASES)[];

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const num = (v: unknown, fallback: number) => (finite(v) ? v : fallback);
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const round = (v: number, digits = 4) => Number(v.toFixed(digits));

/** Position of a spring from 0 toward 1 at time `t` seconds, released at rest. */
function springAt(omega: number, zeta: number, t: number): number {
  if (zeta < 1) {
    const wd = omega * Math.sqrt(1 - zeta * zeta);
    return 1 - Math.exp(-zeta * omega * t) * (Math.cos(wd * t) + ((zeta * omega) / wd) * Math.sin(wd * t));
  }
  if (zeta === 1) return 1 - Math.exp(-omega * t) * (1 + omega * t);
  const s = Math.sqrt(zeta * zeta - 1);
  const r1 = -omega * (zeta - s);
  const r2 = -omega * (zeta + s);
  return 1 - (r2 * Math.exp(r1 * t) - r1 * Math.exp(r2 * t)) / (r2 - r1);
}

/** Seconds until the spring stays within 0.1% of its target (at most 10 s). */
function settleTime(omega: number, zeta: number): number {
  const step = 1 / 1000;
  let last = 0;
  for (let t = 0; t < 10; t += step) if (Math.abs(1 - springAt(omega, zeta, t)) > 0.001) last = t;
  return Math.max(step, last + step);
}

/** The spring's curve over its settle time, as samples from 0 to 1 of progress (values may overshoot 1). */
export function springSamples(t: Transition, count = 48): { seconds: number; values: number[] } {
  let omega: number;
  let zeta: number;
  let seconds: number;
  const timeBased = t.stiffness === undefined && t.damping === undefined && t.mass === undefined && (t.duration !== undefined || t.bounce !== undefined);
  if (timeBased) {
    zeta = clamp(1 - num(t.bounce, 0.2), 0.05, 1);
    omega = 1;
    seconds = settleTime(omega, zeta);
  } else {
    const k = Math.max(1, num(t.stiffness, 400));
    const m = Math.max(0.01, num(t.mass, 1));
    const c = Math.max(0, num(t.damping, 30));
    omega = Math.sqrt(k / m);
    zeta = Math.max(0.01, c / (2 * Math.sqrt(k * m)));
    seconds = settleTime(omega, zeta);
  }
  const values: number[] = [];
  for (let i = 0; i <= count; i++) values.push(i === count ? 1 : springAt(omega, zeta, (seconds * i) / count));
  return { seconds: timeBased ? num(t.duration, 400) / 1000 : seconds, values };
}

const bezier = (p: [number, number, number, number]) => `cubic-bezier(${p.map((v) => round(v, 3)).join(',')})`;

export function easePoints(ease: Ease | undefined): [number, number, number, number] {
  if (Array.isArray(ease) && ease.length === 4 && ease.every(finite)) return [clamp(ease[0], 0, 1), ease[1], clamp(ease[2], 0, 1), ease[3]];
  return EASES[ease as keyof typeof EASES] ?? EASES.easeOut;
}

/** Turns a stored transition into durations and easing strings; `fallback` is used when `t` is missing. */
export function timing(t: Transition | undefined, fallback: Transition = DEFAULT_TRANSITION): Timing {
  const tr = t && typeof t === 'object' ? t : fallback;
  const delay = Math.max(0, num(tr.delay, 0));
  if (tr.type === 'instant') return { duration: 0, delay, easing: 'linear' };
  if (tr.type === 'ease') return { duration: Math.max(0, num(tr.duration, 300)), delay, easing: bezier(easePoints(tr.ease)) };
  const { seconds, values } = springSamples(tr);
  const bouncy = values.some((v) => v > 1.001);
  return {
    duration: Math.round(seconds * 1000),
    delay,
    easing: bouncy ? 'cubic-bezier(.34,1.4,.64,1)' : 'cubic-bezier(.2,.8,.2,1)',
    linear: `linear(${values.map((v) => round(v)).join(',')})`,
  };
}

/** The legacy fixed transition of hover effects and hover variants. */
export const LEGACY_HOVER: Timing = { duration: 200, delay: 0, easing: 'ease', css: '.2s ease' };

/** Data the export runtime reads: duration, delay, easing, and the exact `linear()` curve. */
export const timingData = (t: Timing) => ({ d: t.duration, w: t.delay, e: t.easing, ...(t.linear && { l: t.linear }) });

/**
 * `transition` declarations for these properties, each with its own timing. When a spring is involved, a second
 * declaration with `linear()` follows; browsers without `linear()` drop it and keep the first.
 */
export function transitionDecl(items: [string, Timing][]): string {
  if (!items.length) return '';
  const value = (exact: boolean) => items.map(([prop, t]) => `${prop} ${t.css ?? `${t.duration}ms ${(exact && t.linear) || t.easing} ${t.delay}ms`}`).join(',');
  const first = `transition:${value(false)}`;
  return items.some(([, t]) => t.linear) ? `${first};transition:${value(true)}` : first;
}

/** Points of the curve for a small preview, x and y from 0 to 1 (y may overshoot). */
export function curvePreview(t: Transition | undefined): [number, number][] {
  const tr = t ?? DEFAULT_TRANSITION;
  if (tr.type === 'instant')
    return [
      [0, 0],
      [0, 1],
      [1, 1],
    ];
  if (tr.type === 'ease') {
    const [x1, y1, x2, y2] = easePoints(tr.ease);
    const out: [number, number][] = [];
    for (let i = 0; i <= 32; i++) {
      const s = i / 32;
      const b = (a: number, c: number) => 3 * a * s * (1 - s) ** 2 + 3 * c * s * s * (1 - s) + s ** 3;
      out.push([b(x1, x2), b(y1, y2)]);
    }
    return out;
  }
  const { values } = springSamples(tr, 40);
  return values.map((v, i) => [i / 40, v]);
}

/** Starting values of the appear presets; values set on the appear effect win. */
export const PRESET_VALUES: Record<(typeof APPEAR_PRESETS)[number], MotionValues> = {
  fade: { opacity: 0 },
  slideUp: { opacity: 0, y: 40 },
  slideDown: { opacity: 0, y: -40 },
  slideLeft: { opacity: 0, x: 40 },
  slideRight: { opacity: 0, x: -40 },
  scale: { opacity: 0, scale: 0.8 },
  flip: { opacity: 0, rotateX: 90 },
};

/** Only finite numbers of known keys, so the values are safe to write into CSS and scripts. */
export function cleanValues(v: MotionValues | undefined): MotionValues {
  const out: MotionValues = {};
  if (!v || typeof v !== 'object') return out;
  for (const key of MOTION_KEYS) if (finite(v[key])) out[key] = v[key];
  return out;
}

/** The starting state of an appear effect: preset first, then its own values. */
export function appearFrom(a: Appear): MotionValues {
  const own = cleanValues(a);
  const preset = a.preset ? PRESET_VALUES[a.preset] : undefined;
  // Older files: an effect without a preset starts transparent unless it says otherwise.
  return { ...(preset ?? { opacity: 0 }), ...own };
}

/** The transition of an appear effect: its own, or the older duration/delay with the original curve. */
export function appearTiming(a: Appear): Timing {
  if (a.transition) {
    const t = timing(a.transition);
    return a.delay !== undefined && a.transition.delay === undefined ? { ...t, delay: Math.max(0, num(a.delay, 0)) } : t;
  }
  return timing({ type: 'ease', ease: [0.2, 0.7, 0.2, 1], duration: num(a.duration, 600), delay: num(a.delay, 0) });
}

// ---- validation ----

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const oneOf = (list: readonly string[], v: unknown) => typeof v === 'string' && list.includes(v);

export function transitionErrors(t: unknown, where: string): string[] {
  if (t === undefined) return [];
  if (!isObject(t)) return [`${where}: transition은 객체여야 합니다`];
  const errors: string[] = [];
  if (!oneOf(['spring', 'ease', 'instant'], t.type)) errors.push(`${where}: transition.type은 spring, ease, instant 중 하나여야 합니다`);
  for (const key of ['stiffness', 'damping', 'mass', 'bounce', 'duration', 'delay']) {
    if (t[key] !== undefined && (!finite(t[key]) || (t[key] as number) < 0)) errors.push(`${where}: transition.${key}는 0 이상의 숫자여야 합니다`);
  }
  if (finite(t.bounce) && t.bounce > 1) errors.push(`${where}: transition.bounce는 0에서 1 사이여야 합니다`);
  if (t.ease !== undefined && !oneOf(EASE_NAMES, t.ease) && !(Array.isArray(t.ease) && t.ease.length === 4 && t.ease.every(finite))) {
    errors.push(`${where}: transition.ease는 ${EASE_NAMES.join(', ')} 또는 [x1, y1, x2, y2]여야 합니다`);
  }
  return errors;
}

function valuesErrors(v: unknown, where: string, required = false): string[] {
  if (v === undefined) return required ? [`${where}: 값 객체가 필요합니다`] : [];
  if (!isObject(v)) return [`${where}: 객체여야 합니다`];
  return Object.entries(v).flatMap(([k, x]) =>
    !(MOTION_KEYS as readonly string[]).includes(k)
      ? [`${where}.${k}: ${MOTION_KEYS.join(', ')}만 쓸 수 있습니다`]
      : !finite(x)
        ? [`${where}.${k}: 숫자여야 합니다`]
        : [],
  );
}

const numbers = (o: Record<string, unknown>, keys: string[], where: string) =>
  keys.filter((k) => o[k] !== undefined && !finite(o[k])).map((k) => `${where}.${k}: 숫자여야 합니다`);
const booleans = (o: Record<string, unknown>, keys: string[], where: string) =>
  keys.filter((k) => o[k] !== undefined && typeof o[k] !== 'boolean').map((k) => `${where}.${k}: true 또는 false여야 합니다`);
const strings = (o: Record<string, unknown>, keys: string[], where: string) =>
  keys.filter((k) => o[k] !== undefined && typeof o[k] !== 'string').map((k) => `${where}.${k}: 문자열이어야 합니다`);

function effectErrors(h: unknown, where: string): string[] {
  if (h === undefined) return [];
  if (!isObject(h)) return [`${where}: 객체여야 합니다`];
  return [
    ...numbers(h, ['scale', 'opacity', 'x', 'y', 'rotate'], where),
    ...strings(h, ['background', 'boxShadow'], where),
    ...transitionErrors(h.transition, where),
  ];
}

/** Checks a node's motion and navigation fields; component references are checked in validateDoc. */
export function motionErrors(node: DesignNode, where: string, topLevel: boolean): string[] {
  const n = node as unknown as Record<string, unknown>;
  const errors: string[] = [];
  errors.push(...effectErrors(n.hover, `${where}.hover`), ...effectErrors(n.press, `${where}.press`));
  const a = n.appear;
  if (a !== undefined) {
    const w = `${where}.appear`;
    if (!isObject(a)) errors.push(`${w}: 객체여야 합니다`);
    else {
      if (!oneOf(APPEAR_TRIGGERS, a.trigger)) errors.push(`${w}.trigger: ${APPEAR_TRIGGERS.join(', ')} 중 하나여야 합니다`);
      if (a.preset !== undefined && !oneOf(APPEAR_PRESETS, a.preset)) errors.push(`${w}.preset: ${APPEAR_PRESETS.join(', ')} 중 하나여야 합니다`);
      const { trigger: _t, preset: _p, duration: _d, delay: _l, threshold: _h, offset: _o, replay: _r, exit, transition, ...values } = a;
      errors.push(
        ...valuesErrors(values, w),
        ...numbers(a, ['duration', 'delay', 'threshold', 'offset'], w),
        ...booleans(a, ['replay'], w),
        ...valuesErrors(exit, `${w}.exit`),
        ...transitionErrors(transition, w),
      );
      if (finite(a.threshold) && (a.threshold < 0 || a.threshold > 1)) errors.push(`${w}.threshold: 0에서 1 사이여야 합니다`);
    }
  }
  if (n.loop !== undefined) {
    const w = `${where}.loop`;
    if (!isObject(n.loop)) errors.push(`${w}: 객체여야 합니다`);
    else {
      if (n.loop.type !== undefined && !oneOf(['loop', 'mirror'], n.loop.type)) errors.push(`${w}.type: loop 또는 mirror여야 합니다`);
      errors.push(...valuesErrors(n.loop.to, `${w}.to`, true), ...transitionErrors(n.loop.transition, w));
    }
  }
  if (n.scrollTransform !== undefined) {
    const w = `${where}.scrollTransform`;
    const s = n.scrollTransform;
    if (!isObject(s)) errors.push(`${w}: 객체여야 합니다`);
    else {
      if (s.trigger !== undefined && !oneOf(['layer', 'page'], s.trigger)) errors.push(`${w}.trigger: layer 또는 page여야 합니다`);
      errors.push(...numbers(s, ['start', 'end'], w), ...valuesErrors(s.from, `${w}.from`, true), ...valuesErrors(s.to, `${w}.to`, true));
    }
  }
  if (n.scrollSpeed !== undefined && !finite(n.scrollSpeed)) errors.push(`${where}.scrollSpeed: 숫자여야 합니다`);
  if (n.ticker !== undefined) {
    const w = `${where}.ticker`;
    const t = n.ticker;
    if (!isObject(t)) errors.push(`${w}: 객체여야 합니다`);
    else {
      if (node.type !== 'frame' || !node.layout) errors.push(`${w}: ticker는 스택(layout이 있는 frame)에만 쓸 수 있습니다`);
      if (t.direction !== undefined && !oneOf(['left', 'right', 'up', 'down'], t.direction))
        errors.push(`${w}.direction: left, right, up, down 중 하나여야 합니다`);
      errors.push(...numbers(t, ['speed', 'gap', 'hoverSpeed'], w));
    }
  }
  if (n.textEffect !== undefined) {
    const w = `${where}.textEffect`;
    const t = n.textEffect;
    if (!isObject(t)) errors.push(`${w}: 객체여야 합니다`);
    else {
      if (node.type !== 'text') errors.push(`${w}: textEffect는 text 레이어에만 쓸 수 있습니다`);
      if (t.split !== undefined && !oneOf(['char', 'word', 'line'], t.split)) errors.push(`${w}.split: char, word, line 중 하나여야 합니다`);
      if (t.trigger !== undefined && !oneOf(['load', 'inView'], t.trigger)) errors.push(`${w}.trigger: load 또는 inView여야 합니다`);
      errors.push(
        ...numbers(t, ['stagger'], w),
        ...booleans(t, ['replay'], w),
        ...valuesErrors(t.initial, `${w}.initial`),
        ...transitionErrors(t.transition, w),
      );
    }
  }
  if (n.position !== undefined && !oneOf(['relative', 'absolute', 'fixed', 'sticky'], n.position))
    errors.push(`${where}.position: relative, absolute, fixed, sticky 중 하나여야 합니다`);
  if (n.pin !== undefined) {
    if (!isObject(n.pin)) errors.push(`${where}.pin: 객체여야 합니다`);
    else
      for (const [k, v] of Object.entries(n.pin))
        if (!['top', 'right', 'bottom', 'left'].includes(k) || !finite(v)) errors.push(`${where}.pin.${k}: top, right, bottom, left 숫자만 쓸 수 있습니다`);
  }
  if (n.scrollSection !== undefined && (typeof n.scrollSection !== 'string' || !/^[^\s"'<>#]+$/.test(n.scrollSection)))
    errors.push(`${where}.scrollSection: 공백과 # 없는 이름이어야 합니다`);
  if (n.link !== undefined) {
    const w = `${where}.link`;
    if (!isObject(n.link)) errors.push(`${w}: 객체여야 합니다`);
    else
      errors.push(
        ...strings(n.link, ['frame', 'section', 'url', 'overlay'], w),
        ...booleans(n.link, ['smooth', 'newTab', 'close'], w),
        ...numbers(n.link, ['offset'], w),
      );
  }
  if (n.overlay !== undefined) {
    const w = `${where}.overlay`;
    if (!topLevel || node.type !== 'frame' || node.component) errors.push(`${w}: overlay는 최상위 frame에만 쓸 수 있습니다`);
    if (isObject(n.overlay)) {
      if (n.overlay.placement !== undefined && !oneOf(['center', 'top', 'bottom', 'left', 'right'], n.overlay.placement))
        errors.push(`${w}.placement: center, top, bottom, left, right 중 하나여야 합니다`);
      errors.push(...strings(n.overlay, ['backdrop'], w), ...booleans(n.overlay, ['closeOnBackdrop', 'closeOnEsc'], w));
    } else if (typeof n.overlay !== 'boolean') errors.push(`${w}: true 또는 객체여야 합니다`);
  }
  if (n.pageTransition !== undefined) {
    if (!topLevel || node.type !== 'frame') errors.push(`${where}.pageTransition: 최상위 frame에만 쓸 수 있습니다`);
    errors.push(...pageTransitionErrors(n.pageTransition, `${where}.pageTransition`));
  }
  if (n.interactions !== undefined || n.transition !== undefined) {
    if (!node.component && node.type !== 'instance') errors.push(`${where}: interactions와 transition은 메인 컴포넌트나 instance에만 쓸 수 있습니다`);
    errors.push(...transitionErrors(n.transition, where));
  }
  if (n.interactions !== undefined) {
    if (!Array.isArray(n.interactions)) errors.push(`${where}.interactions: 배열이어야 합니다`);
    else
      n.interactions.forEach((ix: unknown, i: number) => {
        const w = `${where}.interactions[${i}]`;
        if (!isObject(ix)) return errors.push(`${w}: 객체여야 합니다`);
        if (!oneOf(INTERACTION_TRIGGERS, ix.on)) errors.push(`${w}.on: ${INTERACTION_TRIGGERS.join(', ')} 중 하나여야 합니다`);
        if (ix.to === undefined && ix.overlay === undefined) errors.push(`${w}: to(베리언트) 또는 overlay가 필요합니다`);
        if (ix.overlay !== undefined && ix.on !== 'tap') errors.push(`${w}: overlay는 on이 tap일 때만 쓸 수 있습니다`);
        if (ix.on === 'delay' && !finite(ix.delay)) errors.push(`${w}: delay 인터랙션에는 delay(ms)가 필요합니다`);
        if (ix.on === 'scroll' && !finite(ix.offset)) errors.push(`${w}: scroll 인터랙션에는 offset(px)이 필요합니다`);
        errors.push(
          ...numbers(ix, ['delay', 'offset'], w),
          ...booleans(ix, ['toggle', 'replay'], w),
          ...strings(ix, ['overlay'], w),
          ...transitionErrors(ix.transition, w),
        );
      });
  }
  return errors;
}

export function pageTransitionErrors(p: unknown, where: string): string[] {
  if (p === undefined) return [];
  if (!isObject(p)) return [`${where}: 객체여야 합니다`];
  return [
    ...(oneOf(PAGE_TRANSITIONS, p.type) ? [] : [`${where}.type: ${PAGE_TRANSITIONS.join(', ')} 중 하나여야 합니다`]),
    ...transitionErrors(p.transition, where),
  ];
}
