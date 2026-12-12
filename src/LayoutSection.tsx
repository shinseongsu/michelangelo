import { useState } from 'react';
import { NumberField } from './fields';
import type { DesignDoc, Layout } from './doc';
import { columnsOf, MAX_GRID_COLUMNS, paddingOf, SIDES } from './layout';
import type { Side } from './layout';
import { styleNumber, tokenRef } from './tokens';

/** A change to a stack; an `undefined` value removes that field from the file. */
export type LayoutChange = { [K in keyof Layout]?: Layout[K] | undefined };

const SIDE_LABELS: Record<Side, string> = { paddingTop: '위', paddingRight: '오른쪽', paddingBottom: '아래', paddingLeft: '왼쪽' };
const NO_SIDES: LayoutChange = Object.fromEntries(SIDES.map((s) => [s, undefined]));

interface Props {
  doc: DesignDoc;
  layout: Layout;
  style: Record<string, string | number>;
  patchLayout: (change: LayoutChange) => void;
}

/** Grid columns, wrapping, the gap between lines, and per-side padding of an auto layout stack. */
export function LayoutExtras({ doc, layout, style, patchLayout }: Props) {
  const [open, setOpen] = useState(false);
  const grid = layout.direction === 'grid';
  const lines = grid || layout.wrap === true;
  const hasSides = SIDES.some((s) => layout[s] !== undefined || tokenRef(style[s]));
  const showSides = open || hasSides;
  const rowGap = styleNumber(doc, style.rowGap ?? style.gap, layout.rowGap ?? layout.gap);
  const toggleSides = () => {
    if (hasSides) patchLayout(NO_SIDES);
    setOpen(!showSides);
  };
  return (
    <>
      {!grid && (
        <div className="prop-row">
          <span>줄바꿈</span>
          <button
            role="switch"
            aria-checked={layout.wrap === true}
            aria-label="줄바꿈"
            className={`toggle ${layout.wrap ? 'on' : ''}`}
            onClick={() => patchLayout({ wrap: layout.wrap ? undefined : true })}
          />
        </div>
      )}
      {lines && (
        <div className="row">
          {grid && (
            <NumberField
              label="열"
              aria="열 수"
              value={columnsOf(layout)}
              min={1}
              onChange={(n) => patchLayout({ columns: Math.min(MAX_GRID_COLUMNS, Math.max(1, Math.round(n))) })}
            />
          )}
          <NumberField label="줄 간격" value={rowGap} min={0} onChange={(v) => patchLayout({ rowGap: v })} />
        </div>
      )}
      <div className="prop-row">
        <span>면별 여백</span>
        <button role="switch" aria-checked={showSides} aria-label="면별 여백" className={`toggle ${showSides ? 'on' : ''}`} onClick={toggleSides} />
      </div>
      {showSides && (
        <div className="row">
          {SIDES.map((side) => (
            <NumberField
              key={side}
              label={SIDE_LABELS[side]}
              aria={`${SIDE_LABELS[side]} 여백`}
              value={styleNumber(doc, style[side] ?? style.padding, paddingOf(layout, side))}
              min={0}
              onChange={(v) => patchLayout({ [side]: v })}
            />
          ))}
        </div>
      )}
    </>
  );
}
