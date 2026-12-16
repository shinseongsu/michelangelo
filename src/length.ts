import { rust } from './core';

/** A CSS length as a number and its unit: `16` → 16 px, `".01em"` → 0.01 em, `"2px"` → 2 px; anything else is 0 px. */
export const parseLength = (value: unknown): { n: number; unit: string } => rust('parse_length', { value });
