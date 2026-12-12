import type { Appear, Ease, MotionValues, Transition } from './doc';

export const MOTION_KEYS = ['opacity', 'x', 'y', 'scale', 'rotate', 'rotateX', 'rotateY', 'skew'] as const;
export const APPEAR_TRIGGERS = ['load', 'inView', 'scroll', 'scrollDown', 'scrollUp'] as const;
export const APPEAR_PRESETS = ['fade', 'slideUp', 'slideDown', 'slideLeft', 'slideRight', 'scale', 'flip'] as const;
export const PAGE_TRANSITIONS = ['none', 'fade', 'slideLeft', 'slideRight', 'slideUp', 'push', 'scale'] as const;
export const INTERACTION_TRIGGERS = ['tap', 'press', 'mouseEnter', 'mouseLeave', 'delay', 'inView', 'scroll'] as const;

/** Framer's default: a spring. */
export const DEFAULT_TRANSITION: Transition = { type: 'spring', stiffness: 400, damping: 30, mass: 1 };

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

export function easePoints(ease: Ease | undefined): [number, number, number, number] {
  if (Array.isArray(ease) && ease.length === 4 && ease.every(finite)) return [clamp(ease[0], 0, 1), ease[1], clamp(ease[2], 0, 1), ease[3]];
  return EASES[ease as keyof typeof EASES] ?? EASES.easeOut;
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
