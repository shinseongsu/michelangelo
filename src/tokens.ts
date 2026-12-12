import type { DesignDoc } from './doc';

/**
 * Design values (tokens) and their modes. Each token is in a collection (`color` by default) whose modes it has
 * values for: the first mode in `value`, dark in `dark`, others in `values`. `theme` picks the color mode, `modes` the
 * others (the Rust core's `modes.rs` follows the same rules). A token becomes the CSS variable `--token-<id>`, and a style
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
}

/** The collection of tokens without `collection`; its shown mode is `theme`. */
export const COLOR = 'color';
const IMPLICIT_COLOR: TokenCollection = { id: COLOR, name: '색', modes: ['light', 'dark'], media: { dark: '(prefers-color-scheme: dark)' } };

type ModeDoc = Pick<DesignDoc, 'tokens' | 'theme' | 'tokenCollections' | 'modes'>;

/** The collections: `color` first (implicit when not listed), then the listed ones. Same as the Rust core's `modes::collections`. */
export function collectionsOf(doc: ModeDoc): TokenCollection[] {
  const listed = (doc.tokenCollections ?? []).filter((c) => c && typeof c.id === 'string' && Array.isArray(c.modes) && c.modes.length > 0);
  return listed.some((c) => c.id === COLOR) ? listed : [IMPLICIT_COLOR, ...listed];
}

export const usesModes = (doc: ModeDoc) => (doc.tokenCollections ?? []).length > 0;
export const collectionOf = (t: Token) => t.collection || COLOR;

/** The shown mode of each collection: `theme` for color, `modes[id]` for the others, else the first mode. */
export function selectedModes(doc: ModeDoc): Record<string, string> {
  const out: Record<string, string> = {};
  for (const c of collectionsOf(doc)) {
    const want = c.id === COLOR ? doc.theme : doc.modes?.[c.id];
    out[c.id] = want && (c.modes.includes(want) || (c.id === COLOR && want === 'dark')) ? want : c.modes[0];
  }
  return out;
}

const set = (v: TokenValue | undefined) => (v === undefined || v === '' ? undefined : v);

/** A token's value in a mode: `values[mode]`, else `dark` for the mode named dark, else `value`. */
export const valueIn = (t: Token, mode: string): TokenValue => set(t.values?.[mode]) ?? (mode === 'dark' ? set(t.dark) : undefined) ?? t.value;
export const hasOwnValue = (t: Token, mode: string) => set(t.values?.[mode]) !== undefined || (mode === 'dark' && set(t.dark) !== undefined);
export const valueWith = (t: Token, chosen: Record<string, string>): TokenValue => {
  const mode = chosen[collectionOf(t)];
  return mode === undefined ? t.value : valueIn(t, mode);
};

/** The value a token shows in the document's theme (color collection only, as before modes). */
export const themedValue = (t: Token, theme?: Theme): TokenValue => valueIn(t, theme ?? 'light');

/** A mode name as people read it. */
export const modeLabel = (mode: string) => ({ light: '라이트', dark: '다크', default: '기본', large: '큰 글씨', reduced: '줄임' })[mode] ?? mode;

const cssName = (s: string) => s.replace(/[^a-zA-Z0-9_-]/g, '-');
const cssValue = (s: string) => s.replace(/[;{}<>]/g, '');

/** `--token-<id>` CSS variables for the document's shown modes; number tokens are px. */
export function tokenVariables(doc: ModeDoc): Record<string, string> {
  const chosen = selectedModes(doc);
  const vars: Record<string, string> = {};
  for (const t of doc.tokens ?? []) vars[`--token-${cssName(t.id)}`] = cssValue(`${valueWith(t, chosen)}${t.kind === 'number' ? 'px' : ''}`);
  return vars;
}

export const tokenVar = (id: string) => `var(--token-${id})`;

/** The token id when a style value is exactly one token binding, such as "var(--token-brand)". */
export function tokenRef(value: unknown): string | undefined {
  const m = typeof value === 'string' ? value.trim().match(/^var\(--token-([a-zA-Z0-9_-]+)\)$/) : null;
  return m?.[1];
}

/** A style number, following a number token binding; `fallback` when it is neither. */
export function styleNumber(doc: ModeDoc, value: unknown, fallback: number): number {
  const id = tokenRef(value);
  const token = id ? doc.tokens?.find((t) => t.id === id) : undefined;
  const raw = token ? valueWith(token, selectedModes(doc)) : value;
  const n = typeof raw === 'number' ? raw : typeof raw === 'string' ? parseFloat(raw) : NaN;
  return Number.isFinite(n) ? n : fallback;
}

/** The color a style value shows, following a color token binding. */
export function styleColor(doc: ModeDoc, value: unknown): string {
  const id = tokenRef(value);
  const token = id ? doc.tokens?.find((t) => t.id === id) : undefined;
  return String(token ? valueWith(token, selectedModes(doc)) : (value ?? ''));
}

/** A new token id from its name: letters, digits, `_` and `-` only, and not taken yet. */
export function tokenIdFor(name: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  const base =
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'token';
  let id = base;
  for (let i = 2; used.has(id); i++) id = `${base}-${i}`;
  return id;
}
