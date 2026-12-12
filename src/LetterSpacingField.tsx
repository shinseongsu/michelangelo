import { NumberField } from './fields';
import { parseLength } from './length';

/**
 * 자간: a number is px, as the canvas and the site draw it; a string keeps its unit (`.01em`, `-0.02em`), so a value
 * written in em stays in em while it is edited. Number("…em") was NaN before, which the field showed.
 */
export function LetterSpacingField({ value, onChange }: { value: unknown; onChange: (v: number | string) => void }) {
  const { n, unit } = parseLength(value);
  const em = unit === 'em';
  return (
    <NumberField
      label={em ? '자간 em' : '자간'}
      value={n}
      step={em ? 0.01 : 0.1}
      onChange={(v) => onChange(unit === 'px' && typeof value !== 'string' ? v : `${Number(v.toFixed(em ? 3 : 2))}${unit}`)}
    />
  );
}
