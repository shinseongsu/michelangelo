import { useState } from 'react';
import type { ReactNode } from 'react';
import { Icon } from './Icons';
import type { IconName } from './Icons';

export function NumberField({
  label,
  value,
  onChange,
  min,
  step = 1,
  aria,
}: {
  label: string;
  value: number;
  onChange: (n: number) => void;
  min?: number;
  step?: number;
  aria?: string;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const clamp = (n: number) => (min === undefined ? n : Math.max(min, n));
  const scrub = (e: React.PointerEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startValue = value;
    const move = (ev: PointerEvent) => onChange(clamp(Number((startValue + Math.round(ev.clientX - startX) * step).toFixed(2))));
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };
  const flush = () => {
    if (draft === null) return;
    const n = Number(draft);
    if (draft.trim() !== '' && Number.isFinite(n)) onChange(clamp(n));
    setDraft(null);
  };
  return (
    <label className="field">
      <span className="field-label" onPointerDown={scrub}>
        {label}
      </span>
      <input
        aria-label={aria ?? label}
        value={draft ?? String(Number(value.toFixed(2)))}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={flush}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
          if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
            e.preventDefault();
            onChange(clamp(value + (e.key === 'ArrowUp' ? step : -step) * (e.shiftKey ? 10 : 1)));
          }
        }}
      />
    </label>
  );
}

export const toHex = (value: unknown) => (typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value) ? value : '#000000');

/** `swatch` is the color the value shows, when it is not a plain hex color (such as a design value binding). */
export function ColorField({ value, onChange, label, swatch }: { value: string; onChange: (v: string) => void; label: string; swatch?: string }) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <div className="color-field">
      <input type="color" aria-label={`${label} 색상 선택`} value={toHex(swatch ?? value)} onChange={(e) => onChange(e.target.value)} />
      <input
        aria-label={label}
        value={draft ?? value}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => {
          if (draft !== null && draft !== '') onChange(draft);
          setDraft(null);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
        }}
      />
    </div>
  );
}

export function Section({ title, icon, action, children }: { title: string; icon?: IconName; action?: ReactNode; children?: ReactNode }) {
  return (
    <section className="section">
      <header>
        {icon ? (
          <h3 className="with-icon">
            <Icon name={icon} size={12} />
            <span>{title}</span>
          </h3>
        ) : (
          <h3>{title}</h3>
        )}
        {action}
      </header>
      {children}
    </section>
  );
}

export const AddButton = ({ onClick, label }: { onClick: () => void; label: string }) => (
  <button className="icon-btn" aria-label={label} onClick={onClick}>
    <Icon name="plus" size={13} />
  </button>
);
export const RemoveButton = ({ onClick, label }: { onClick: () => void; label: string }) => (
  <button className="icon-btn" aria-label={label} onClick={onClick}>
    <Icon name="minus" size={13} />
  </button>
);
