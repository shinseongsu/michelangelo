import type { DesignNode, Layout } from './doc';
import { tokenRef } from './tokens';

/**
 * Auto layout stacks: a `row` or `column` flex stack (optionally wrapping) or a `grid` of equal columns.
 * `rowGap` and the per-side paddings override the shared `gap` and `padding`. All spacing values are px numbers.
 */
export type Direction = Layout['direction'];
export const DIRECTIONS: Direction[] = ['row', 'column', 'grid'];
export const SIDES = ['paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft'] as const;
export type Side = (typeof SIDES)[number];
export const SPACING_KEYS = ['gap', 'padding', 'rowGap', ...SIDES] as const;
export type SpacingKey = (typeof SPACING_KEYS)[number];
export const MAX_GRID_COLUMNS = 100;
export const DEFAULT_COLUMNS = 3;

const FLEX_ALIGN = { start: 'flex-start', center: 'center', end: 'flex-end', between: 'space-between' } as const;
const isNumber = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);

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

export interface LayoutIssues {
  errors: string[];
  warnings: string[];
}

/** Problems with a node's `layout`; `where` is the node's JSON path. */
export function layoutIssues(node: DesignNode, where: string): LayoutIssues {
  const out: LayoutIssues = { errors: [], warnings: [] };
  const layout = node.layout as unknown;
  if (layout === undefined || layout === null) return out;
  const at = `${where}.layout`;
  if (!isObject(layout)) {
    out.errors.push(`${at}: 객체여야 합니다 (예: { "direction": "column", "gap": 16, "padding": 16, "align": "start", "justify": "start" })`);
    return out;
  }
  if (!DIRECTIONS.includes(layout.direction as Direction)) out.errors.push(`${at}.direction: row, column, grid 중 하나여야 합니다 (예: "column")`);
  for (const key of SPACING_KEYS) {
    const value = layout[key];
    const required = key === 'gap' || key === 'padding';
    if (value === undefined && !required) continue;
    if (isNumber(value) && value >= 0) continue;
    const fix = tokenRef(value)
      ? `디자인 값은 layout이 아니라 style.${key}에 "${value}"로 쓰고, layout.${key}에는 숫자를 두세요`
      : `단위 없이 숫자만 쓰세요 (예: 16 → 16px)`;
    out.errors.push(`${at}.${key}: ${value === undefined ? '필요합니다. ' : ''}0 이상의 숫자여야 합니다. ${fix}`);
  }
  const columns = layout.columns;
  if (columns !== undefined && (!Number.isInteger(columns) || (columns as number) < 1 || (columns as number) > MAX_GRID_COLUMNS)) {
    out.errors.push(`${at}.columns: 1–${MAX_GRID_COLUMNS} 사이 정수여야 합니다 (예: 3)`);
  }
  if (layout.wrap !== undefined && typeof layout.wrap !== 'boolean')
    out.warnings.push(`${at}.wrap: true 또는 false로 쓰세요 (지금 값 ${JSON.stringify(layout.wrap)})`);
  return out;
}

/** Layout warnings for every node in the document; errors are reported by `validateDoc`. */
export function layoutWarnings(nodes: unknown): string[] {
  const out: string[] = [];
  const walk = (list: unknown, path: string) => {
    if (!Array.isArray(list)) return;
    list.forEach((n, i) => {
      if (!isObject(n)) return;
      const where = `${path}[${i}]`;
      out.push(...layoutIssues(n as unknown as DesignNode, where).warnings);
      walk(n.children, `${where}.children`);
    });
  };
  walk(nodes, 'nodes');
  return out;
}
