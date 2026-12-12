import type { DesignDoc } from './doc';

/**
 * Design values (tokens) and the light/dark theme. A token becomes the CSS variable `--token-<id>`, and a style
 * value binds to it with `"var(--token-<id>)"`. `number` tokens are px and are stored as JSON numbers; a number
 * written as a string ("4", as older files did) still works but `validate` warns about it.
 */
export type TokenKind = 'color' | 'number' | 'string';
export type TokenValue = string | number;

export interface Token {
  id: string;
  name: string;
  kind: TokenKind;
  value: TokenValue;
  /** Used instead of `value` while the document's `theme` is `dark`. */
  dark?: TokenValue;
}

export type Theme = 'light' | 'dark';

/** The value a token shows in the document's theme. */
export const themedValue = (t: Token, theme?: Theme): TokenValue => (theme === 'dark' && t.dark !== undefined && t.dark !== '' ? t.dark : t.value);

const cssName = (s: string) => s.replace(/[^a-zA-Z0-9_-]/g, '-');
const cssValue = (s: string) => s.replace(/[;{}<>]/g, '');

/** `--token-<id>` CSS variables for the document's theme; number tokens are px. */
export function tokenVariables(doc: Pick<DesignDoc, 'tokens' | 'theme'>): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const t of doc.tokens ?? []) vars[`--token-${cssName(t.id)}`] = cssValue(`${themedValue(t, doc.theme)}${t.kind === 'number' ? 'px' : ''}`);
  return vars;
}

export const tokenVar = (id: string) => `var(--token-${id})`;

/** The token id when a style value is exactly one token binding, such as "var(--token-brand)". */
export function tokenRef(value: unknown): string | undefined {
  const m = typeof value === 'string' ? value.trim().match(/^var\(--token-([a-zA-Z0-9_-]+)\)$/) : null;
  return m?.[1];
}

/** A style number, following a number token binding; `fallback` when it is neither. */
export function styleNumber(doc: Pick<DesignDoc, 'tokens' | 'theme'>, value: unknown, fallback: number): number {
  const id = tokenRef(value);
  const token = id ? doc.tokens?.find((t) => t.id === id) : undefined;
  const raw = token ? themedValue(token, doc.theme) : value;
  const n = typeof raw === 'number' ? raw : typeof raw === 'string' ? parseFloat(raw) : NaN;
  return Number.isFinite(n) ? n : fallback;
}

/** The color a style value shows, following a color token binding. */
export function styleColor(doc: Pick<DesignDoc, 'tokens' | 'theme'>, value: unknown): string {
  const id = tokenRef(value);
  const token = id ? doc.tokens?.find((t) => t.id === id) : undefined;
  return String(token ? themedValue(token, doc.theme) : (value ?? ''));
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
