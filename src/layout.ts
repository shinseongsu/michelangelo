import type { DesignNode, Layout } from './doc';
import { tokenRef } from './tokens';

/**
 * Auto layout stacks: a `row` or `column` flex stack (optionally wrapping) or a `grid` of equal columns.
 * `rowGap` and the per-side paddings override the shared `gap` and `padding`. All spacing values are px numbers.
 */
export type Direction = Layout['direction'];
export const SIDES = ['paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft'] as const;
export type Side = (typeof SIDES)[number];
export const SPACING_KEYS = ['gap', 'padding', 'rowGap', ...SIDES] as const;
export type SpacingKey = (typeof SPACING_KEYS)[number];
export const MAX_GRID_COLUMNS = 100;
export const DEFAULT_COLUMNS = 3;

const FLEX_ALIGN = { start: 'flex-start', center: 'center', end: 'flex-end', between: 'space-between' } as const;

type Css = Record<string, string | number>;

/** CSS for a stack without per-side or design value spacing: what `stackCss` starts from. */
export function layoutCss(layout: Layout): Css {
  const grid = layout.direction === 'grid';
  return {
    display: grid ? 'grid' : 'flex',
    ...(grid ? { gridTemplateColumns: `repeat(${columnsOf(layout)}, minmax(0, 1fr))` } : { flexDirection: layout.direction }),
    // Only an explicit `wrap` sets flex-wrap, so an older `style.flexWrap` keeps working.
    ...(!grid && layout.wrap !== undefined && { flexWrap: layout.wrap ? 'wrap' : 'nowrap' }),
    gap: layout.gap,
    padding: layout.padding,
    alignItems: FLEX_ALIGN[layout.align ?? 'start'],
    justifyContent: FLEX_ALIGN[layout.justify ?? 'start'],
  };
}

export const columnsOf = (layout: Layout) => (Number.isInteger(layout.columns) ? layout.columns! : DEFAULT_COLUMNS);

/** A spacing value bound to a design value in `style`, such as "var(--token-space)". */
const bound = (node: DesignNode, key: SpacingKey) => (tokenRef(node.style?.[key]) ? (node.style![key] as string) : undefined);

/**
 * Adds a stack's CSS to `css` (which starts as the node's `style`). Spacing bound to a design value in `style`
 * wins over the layout's numbers. With `rowGap` or a per-side padding, the shorthand is written out as longhands
 * (row-gap/column-gap, padding-top…), so no shorthand comes after a longhand and undoes it.
 */
export function stackCss(css: Css, node: DesignNode) {
  const layout = node.layout!;
  Object.assign(css, layoutCss(layout));
  const gap = bound(node, 'gap') ?? layout.gap;
  const padding = bound(node, 'padding') ?? layout.padding;
  css.gap = gap;
  css.padding = padding;
  const put = (key: string, value: string | number) => {
    delete css[key];
    css[key] = value;
  };
  const rowGap = bound(node, 'rowGap') ?? layout.rowGap;
  if (rowGap !== undefined) {
    delete css.gap;
    put('rowGap', rowGap);
    put('columnGap', gap);
  }
  const sides = SIDES.map((side) => bound(node, side) ?? layout[side]);
  if (sides.some((v) => v !== undefined)) {
    delete css.padding;
    SIDES.forEach((side, i) => put(side, sides[i] ?? padding));
  }
}

/** The spacing a stack shows on one side: the side's own value, else the shared padding. */
export const paddingOf = (layout: Layout, side: Side) => layout[side] ?? layout.padding;
