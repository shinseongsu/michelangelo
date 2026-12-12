import type { DesignDoc } from './doc';

/**
 * Design values (tokens) and the light/dark theme. A token becomes the CSS variable `--token-<id>`, and a style
 * value binds to it with `"var(--token-<id>)"`. `number` tokens are px and are stored as JSON numbers; a number
 * written as a string ("4", as older files did) still works but `validate` warns about it.
 */
export type TokenKind = 'color' | 'number' | 'string';
export const TOKEN_KINDS: TokenKind[] = ['color', 'number', 'string'];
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

export const TOKEN_ID = /^[a-zA-Z0-9_-]+$/;
const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
/** A number written as a string, such as "4" or "-1.5". */
const numericString = (v: unknown): v is string => typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v));

export interface Issues {
  errors: string[];
  warnings: string[];
}

/** Checks one `value` or `dark` of a token; `at` is its JSON path. */
function checkValue(kind: TokenKind, value: unknown, at: string, out: Issues) {
  if (kind === 'number') {
    if (typeof value === 'number' && Number.isFinite(value)) return;
    if (numericString(value)) out.warnings.push(`${at}: 숫자를 문자열 "${value}"로 썼습니다. 따옴표 없이 ${Number(value)}로 쓰세요 (number 토큰은 px)`);
    else out.errors.push(`${at}: number 토큰의 값은 숫자여야 합니다. 단위 없이 숫자만 쓰세요 (예: 16 → 16px)`);
  } else if (typeof value !== 'string') {
    out.errors.push(`${at}: ${kind} 토큰의 값은 문자열이어야 합니다 (예: ${kind === 'color' ? '"#6366f1"' : '"Pretendard"'})`);
  }
}

/** Problems with `tokens` and `theme`. Errors make the file invalid; warnings do not. */
export function tokenIssues(doc: Record<string, unknown>): Issues {
  const out: Issues = { errors: [], warnings: [] };
  if (doc.theme !== undefined && doc.theme !== 'light' && doc.theme !== 'dark') out.errors.push('theme: light 또는 dark가 필요합니다');
  if (doc.tokens === undefined) return out;
  if (!Array.isArray(doc.tokens)) {
    out.errors.push('tokens: 배열이어야 합니다 (예: [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#6366f1" }])');
    return out;
  }
  const seen = new Set<string>();
  doc.tokens.forEach((t, i) => {
    const at = `tokens[${i}]`;
    if (!isObject(t)) return out.errors.push(`${at}: id, name, kind, value가 있는 객체여야 합니다`);
    if (typeof t.id !== 'string' || !TOKEN_ID.test(t.id)) out.errors.push(`${at}.id: 영문·숫자·_·-로만 된 문자열이어야 합니다 (예: "space-small")`);
    else if (seen.has(t.id)) out.errors.push(`${at}.id: id 중복 "${t.id}". 다른 id로 바꾸세요`);
    else seen.add(t.id);
    if (typeof t.name !== 'string') out.errors.push(`${at}.name: 문자열이 필요합니다`);
    if (!TOKEN_KINDS.includes(t.kind as TokenKind)) return out.errors.push(`${at}.kind: ${TOKEN_KINDS.join(', ')} 중 하나여야 합니다`);
    checkValue(t.kind as TokenKind, t.value, `${at}.value`, out);
    if (t.dark !== undefined) checkValue(t.kind as TokenKind, t.dark, `${at}.dark`, out);
  });
  return out;
}

const TOKEN_REF = /var\(--token-([a-zA-Z0-9_-]+)\)/g;

/** Style values that name a token the document does not have. Only a warning: the browser ignores the value. */
export function missingTokenRefs(doc: DesignDoc): string[] {
  const ids = new Set((Array.isArray(doc.tokens) ? doc.tokens : []).map((t) => t?.id));
  const out: string[] = [];
  const walk = (value: unknown, at: string) => {
    if (typeof value === 'string') {
      if (value.startsWith('data:')) return;
      for (const m of value.matchAll(TOKEN_REF)) if (!ids.has(m[1])) out.push(`${at}: 없는 디자인 값 "${m[1]}"을 씁니다. tokens에 추가하거나 값을 바꾸세요`);
    } else if (Array.isArray(value)) value.forEach((v, i) => walk(v, `${at}[${i}]`));
    else if (isObject(value)) for (const [k, v] of Object.entries(value)) walk(v, `${at}.${k}`);
  };
  if (Array.isArray(doc.nodes)) doc.nodes.forEach((n, i) => walk(n, `nodes[${i}]`));
  return out;
}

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

export const variableCss = (doc: Pick<DesignDoc, 'tokens' | 'theme'>) =>
  Object.entries(tokenVariables(doc))
    .map(([k, v]) => `${k}:${v}`)
    .join(';');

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
