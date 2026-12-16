import { rust } from './core';
import type { DesignDoc } from './doc';

/**
 * Design values (tokens) and their modes. Each token is in a collection (`color` by default) whose modes it has
 * values for: the first mode in `value`, dark in `dark`, others in `values`. `theme` picks the color mode, `modes` the
 * others. The rules are the Rust core's `modes.rs` and `tokens.rs`, run here as WebAssembly on the mode part of the document. A token becomes the CSS variable `--token-<id>`, and a style
 * value binds to it with `"var(--token-<id>)"`. `number` tokens are px and are stored as JSON numbers; a number
 * written as a string ("4", as older files did) still works but `validate` warns about it.
 */
export type TokenKind = 'color' | 'number' | 'string';
export type TokenValue = string | number;

export interface Token {
  id: string;
  name: string;
  kind: TokenKind;
  /** The value in the first mode of the token's collection (light for color). */
  value: TokenValue;
  /** The value in the mode named `dark` (the color collection's dark theme). */
  dark?: TokenValue;
  /** The collection (`tokenCollections` id); `color` when unset. */
  collection?: string;
  /** Values in other modes, by mode name. */
  values?: Record<string, TokenValue>;
  /** `""` for a unitless number (a line height); number tokens are px otherwise. */
  unit?: '' | 'px';
  /** Kept from a DTCG file. */
  description?: string;
  extensions?: Record<string, unknown>;
}

/** A mode of the color collection; `light` and `dark` unless the document lists more. */
export type Theme = string;

/** A group of tokens whose values change together by mode (color: light/dark, text size: default/large). */
export interface TokenCollection {
  id: string;
  name: string;
  modes: string[];
  /** Mode → media query that turns it on in the exported site. */
  media?: Record<string, string>;
  /** The collection this one extends: it has that collection's modes and tokens and only overrides values. */
  extends?: string;
  /** For an extension: token id → mode → value. */
  overrides?: Record<string, Record<string, TokenValue>>;
  /** A viewport-width collection: mode → smallest width (px) it applies from. */
  viewport?: Record<string, number>;
  /** A 글자 배율 collection: mode → how much larger text is (1, 1.3). */
  fontScale?: Record<string, number>;
}

/** The collection of tokens without `collection`; its shown mode is `theme`. */
export const COLOR = 'color';

type ModeDoc = Pick<DesignDoc, 'tokens' | 'theme' | 'tokenCollections' | 'modes' | 'extended'>;

/** The part of the document the token rules read. */
const modePart = (doc: ModeDoc): ModeDoc => ({
  tokens: doc.tokens,
  theme: doc.theme,
  tokenCollections: doc.tokenCollections,
  modes: doc.modes,
  extended: doc.extended,
});

interface ModeView {
  collections: TokenCollection[];
  selected: Record<string, string>;
  shown: Record<string, string>;
  applied: Token[];
  /** Viewport variables by frame width. */
  viewport: Map<number, Record<string, string>>;
  variables?: Record<string, string>;
}

/**
 * What the core says about the mode part, kept while that part is the same objects: the canvas asks on every render,
 * and the part changes only when tokens or modes are edited.
 */
let last: { key: unknown[]; view: ModeView } | undefined;
function viewOf(doc: ModeDoc): ModeView {
  const key = [doc.tokens, doc.theme, doc.tokenCollections, doc.modes, doc.extended];
  if (last && last.key.every((k, i) => k === key[i])) return last.view;
  const view = { ...rust<Omit<ModeView, 'viewport'>>('mode_view', { doc: modePart(doc) }), viewport: new Map() };
  last = { key, view };
  return view;
}

/** The collection an extension finally extends (itself when it extends nothing). */
export const rootOf = (all: TokenCollection[], id: string): string => rust('root_of', { collections: all, id });

/** The collections: `color` first (implicit when not listed), then the listed ones; an extension gets its root's modes. */
export const collectionsOf = (doc: ModeDoc): TokenCollection[] => viewOf(doc).collections;

/** The extensions shown for their root collections (`extended`), when they are real extensions of it. */
export const shownExtensions = (doc: ModeDoc): Record<string, string> => viewOf(doc).shown;

/** The tokens with an extension's overrides written in (its whole chain, nearest last). */
export const tokensWithExtension = (doc: ModeDoc, ext: string): Token[] => rust('tokens_with_extension', { doc: modePart(doc), ext });

/** The document as it shows: the picked extensions' overrides written into its tokens. */
export const appliedTokens = (doc: ModeDoc): Token[] => viewOf(doc).applied;

/** One mode's value written the way the format keeps it (first mode in `value`, color's dark in `dark`, others in `values`). */
export const putModeValue = (t: Token, c: TokenCollection, mode: string, v: TokenValue | undefined): Token =>
  rust('put_mode_value', { token: t, collection: c, mode, value: v ?? null });

/** CSS variables a frame of `width` px sets for viewport-width collections (empty when there are none). */
export function viewportVariables(doc: ModeDoc, width: number): Record<string, string> {
  const view = viewOf(doc);
  let vars = view.viewport.get(width);
  if (!vars) {
    vars = rust<Record<string, string>>('viewport_variables', { doc: modePart(doc), width });
    view.viewport.set(width, vars);
  }
  return vars;
}

/** The CSS unit of a token's values: px for numbers unless `unit` is "". */
export const unitOf = (t: Token): '' | 'px' => rust('unit_of', { token: t });

export const usesModes = (doc: ModeDoc): boolean => rust('uses_modes', { doc: { tokenCollections: doc.tokenCollections } });
export const collectionOf = (t: Token): string => rust('collection_of', { token: t });

/** The shown mode of each collection: `theme` for color, `modes[id]` for the others, else the first mode. */
export const selectedModes = (doc: ModeDoc): Record<string, string> => ({ ...viewOf(doc).selected });

/** A token's value in a mode: `values[mode]`, else `dark` for the mode named dark, else `value`. */
export const valueIn = (t: Token, mode: string): TokenValue => rust('value_in', { token: t, mode });
export const hasOwnValue = (t: Token, mode: string): boolean => rust('has_value', { token: t, mode });
export const valueWith = (t: Token, chosen: Record<string, string>): TokenValue => rust('value_with', { token: t, chosen });

/** A mode name as people read it. */
export const modeLabel = (mode: string): string => rust('mode_label', { mode });

/** `--token-<id>` CSS variables for the document's shown modes and extensions; number tokens are px. */
export function tokenVariables(doc: ModeDoc): Record<string, string> {
  const view = viewOf(doc);
  view.variables ??= rust<Record<string, string>>('token_variables', { doc: modePart(doc) });
  return view.variables;
}

export const tokenVar = (id: string) => `var(--token-${id})`;

/**
 * The token id when a style value is exactly one token binding, such as "var(--token-brand)". Kept here (the core's
 * `tokens::token_ref` is the same rule) because the canvas reads it for every stack on every render.
 */
export function tokenRef(value: unknown): string | undefined {
  const m = typeof value === 'string' ? value.trim().match(/^var\(--token-([a-zA-Z0-9_-]+)\)$/) : null;
  return m?.[1];
}

/** A style number, following a number token binding; `fallback` when it is neither. */
export function styleNumber(doc: ModeDoc, value: unknown, fallback: number): number {
  const raw = tokenRef(value) ? rust<unknown>('style_value', { doc: modePart(doc), value }) : value;
  const n = typeof raw === 'number' ? raw : typeof raw === 'string' ? parseFloat(raw) : NaN;
  return Number.isFinite(n) ? n : fallback;
}

/** The color a style value shows, following a color token binding. */
export function styleColor(doc: ModeDoc, value: unknown): string {
  const raw = tokenRef(value) ? rust<unknown>('style_value', { doc: modePart(doc), value }) : value;
  return String(raw ?? '');
}

/** A new token id from its name: letters, digits, `_` and `-` only, and not taken yet. */
export const tokenIdFor = (name: string, taken: Iterable<string>): string => rust('free_id', { name, fallback: 'token', taken: [...taken] });
