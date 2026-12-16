import { rust } from './core';
import type { Appear, Ease, MotionValues, Transition } from './doc';

/**
 * Motion names the format allows (types are made from them). Springs, easing curves, and appear presets are the Rust
 * core's `motion.rs`, the same code the exported site's CSS comes from.
 */

export const MOTION_KEYS = ['opacity', 'x', 'y', 'scale', 'rotate', 'rotateX', 'rotateY', 'skew'] as const;
export const APPEAR_TRIGGERS = ['load', 'inView', 'scroll', 'scrollDown', 'scrollUp'] as const;
export const APPEAR_PRESETS = ['fade', 'slideUp', 'slideDown', 'slideLeft', 'slideRight', 'scale', 'flip'] as const;
export const PAGE_TRANSITIONS = ['none', 'fade', 'slideLeft', 'slideRight', 'slideUp', 'push', 'scale'] as const;
export const INTERACTION_TRIGGERS = ['tap', 'press', 'mouseEnter', 'mouseLeave', 'delay', 'inView', 'scroll'] as const;

export const EASE_NAMES = ['linear', 'easeIn', 'easeOut', 'easeInOut'] as const;

let defaults: { transition: Transition; presets: Record<(typeof APPEAR_PRESETS)[number], MotionValues> } | undefined;
const loaded = () =>
  (defaults ??= {
    transition: rust<Transition>('default_transition', {}),
    presets: rust<Record<(typeof APPEAR_PRESETS)[number], MotionValues>>('preset_values', {}),
  });

/** Framer's default: a spring. */
export const defaultTransition = (): Transition => loaded().transition;

/** Starting values of the appear presets; values set on the appear effect win. */
export const presetValues = (): Record<(typeof APPEAR_PRESETS)[number], MotionValues> => loaded().presets;

/** The spring's curve over its settle time, as samples from 0 to 1 of progress (values may overshoot 1). */
export const springSamples = (t: Transition, count = 48): { seconds: number; values: number[] } => rust('spring_samples', { transition: t, count });

export const easePoints = (ease: Ease | undefined): [number, number, number, number] => rust('ease_points', { ease });

/** Points of the curve for a small preview, x and y from 0 to 1 (y may overshoot). */
export const curvePreview = (t: Transition | undefined): [number, number][] => rust('curve_preview', { transition: t });

/** Only finite numbers of known keys, so the values are safe to write into CSS and scripts. */
export const cleanValues = (v: MotionValues | undefined): MotionValues => rust('clean_values', { values: v });

/** The starting state of an appear effect: preset first, then its own values. */
export const appearFrom = (a: Appear): MotionValues => rust('appear_from', { appear: a });
