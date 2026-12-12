/** A CSS length as a number and its unit: `16` → 16 px, `".01em"` → 0.01 em, `"2px"` → 2 px; anything else is 0 px. */
export function parseLength(value: unknown): { n: number; unit: string } {
  if (typeof value === 'number') return { n: Number.isFinite(value) ? value : 0, unit: 'px' };
  const m = typeof value === 'string' ? value.trim().match(/^(-?(?:\d+\.?\d*|\.\d+))(px|em|rem|%)?$/) : null;
  if (!m) return { n: 0, unit: 'px' };
  return { n: Number(m[1]), unit: m[2] ?? 'px' };
}
