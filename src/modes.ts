import type { DesignDoc } from './doc';
import { COLOR, collectionOf, collectionsOf, putModeValue } from './tokens';
import type { Token, TokenCollection, TokenValue } from './tokens';

/**
 * Edits of token collections and modes the design panel makes, written the way the format keeps them (the Rust
 * core's `library/token_modes.rs` makes the same edits for the MCP tools): the first mode in `value`, the color
 * collection's dark in `dark`, other modes in `values`. A document that only uses light and dark keeps its shape.
 */

/** Ready-made collections people add from the panel. */
export const PRESETS: TokenCollection[] = [
  { id: 'text-scale', name: '글자 배율', modes: ['default', 'large'], fontScale: { default: 1, large: 1.3 } },
  { id: 'viewport', name: '화면 너비', modes: ['base', 'md', 'lg'], viewport: { base: 0, md: 768, lg: 1280 } },
  { id: 'motion', name: '모션', modes: ['default', 'reduced'], media: { reduced: '(prefers-reduced-motion: reduce)' } },
  { id: 'brand', name: '브랜드', modes: ['a', 'b'] },
];

/** Sets one mode's value of a token; `undefined` removes it so the mode shows the first mode's value. */
export const setModeValue = (t: Token, c: TokenCollection, mode: string, v: TokenValue | undefined): Token => putModeValue(t, c, mode, v);

/** Moves a token to another collection, dropping values of modes that collection does not have. */
export function moveToken(t: Token, to: TokenCollection): Token {
  const next: Token = { ...t };
  if (to.id === COLOR) delete next.collection;
  else next.collection = to.id;
  if (next.values) {
    const kept = Object.fromEntries(Object.entries(next.values).filter(([m]) => to.modes.includes(m)));
    if (Object.keys(kept).length) next.values = kept;
    else delete next.values;
  }
  if (!to.modes.includes('dark')) delete next.dark;
  return next;
}

/** The document with a collection added or replaced. The implicit color collection becomes listed when changed. */
export function putCollection(doc: DesignDoc, c: TokenCollection): DesignDoc {
  const list = doc.tokenCollections ?? [];
  const old = collectionsOf(doc).find((x) => x.id === c.id);
  const gone = old ? old.modes.filter((m) => !c.modes.includes(m)) : [];
  const tokens = doc.tokens?.map((t) => {
    if (collectionOf(t) !== c.id || !gone.length) return t;
    let next = t;
    for (const m of gone) next = setModeValue(next, old!, m, undefined);
    return next;
  });
  const next: DesignDoc = { ...doc, tokenCollections: list.some((x) => x.id === c.id) ? list.map((x) => (x.id === c.id ? c : x)) : [...list, c] };
  if (tokens) next.tokens = tokens;
  if (next.modes?.[c.id] && !c.modes.includes(next.modes[c.id])) {
    const { [c.id]: _gone, ...rest } = next.modes;
    if (Object.keys(rest).length) next.modes = rest;
    else delete next.modes;
  }
  if (c.id === COLOR && next.theme && !c.modes.includes(next.theme)) delete next.theme;
  return next;
}

/** The document without a collection that no token is in. */
export function removeCollection(doc: DesignDoc, id: string): DesignDoc {
  const list = (doc.tokenCollections ?? []).filter((c) => c.id !== id);
  const { tokenCollections: _list, modes, ...rest } = doc;
  const picked = modes ? Object.fromEntries(Object.entries(modes).filter(([k]) => k !== id)) : {};
  return { ...rest, ...(list.length && { tokenCollections: list }), ...(list.length && Object.keys(picked).length && { modes: picked }) };
}

/** Picks the shown mode of a collection; color is `theme`. */
export function selectMode(doc: DesignDoc, collection: string, mode: string): DesignDoc {
  if (collection === COLOR) {
    const { theme: _old, ...rest } = doc;
    return mode === 'light' && doc.theme === undefined ? rest : { ...rest, theme: mode };
  }
  return { ...doc, modes: { ...doc.modes, [collection]: mode } };
}

/** A mode name that is not taken in the collection yet. */
export function freeModeName(c: TokenCollection, wanted: string): string {
  const base =
    wanted
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'mode';
  let name = base;
  for (let i = 2; c.modes.includes(name); i++) name = `${base}-${i}`;
  return name;
}

/** Picks the extension shown for a collection (`null` shows the collection itself). */
export function pickExtension(doc: DesignDoc, root: string, ext: string | null): DesignDoc {
  const { [root]: _old, ...rest } = doc.extended ?? {};
  const next = ext ? { ...rest, [root]: ext } : rest;
  const { extended: _e, ...without } = doc;
  return Object.keys(next).length ? { ...without, extended: next } : without;
}

/** Adds an extension of a collection, shown right away; its id comes from the name. */
export function addExtension(doc: DesignDoc, parent: string, name: string): DesignDoc {
  const taken = new Set(collectionsOf(doc).map((c) => c.id));
  const base =
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, '-')
      .replace(/^-+|-+$/g, '') || `${parent}-ext`;
  let id = base;
  for (let i = 2; taken.has(id); i++) id = `${base}-${i}`;
  const c: TokenCollection = { id, name: name.trim() || id, extends: parent, overrides: {}, modes: [] };
  const { modes: _m, ...stored } = c;
  return pickExtension({ ...doc, tokenCollections: [...(doc.tokenCollections ?? []), stored as TokenCollection] }, parent, id);
}

/** Sets (or with `undefined` takes back) an extension's override of one token in one mode. */
export function setOverride(doc: DesignDoc, ext: string, token: string, mode: string, v: TokenValue | undefined): DesignDoc {
  const tokenCollections = (doc.tokenCollections ?? []).map((c) => {
    if (c.id !== ext) return c;
    const mine = { ...c.overrides?.[token] };
    if (v === undefined) delete mine[mode];
    else mine[mode] = v;
    const overrides = { ...c.overrides };
    if (Object.keys(mine).length) overrides[token] = mine;
    else delete overrides[token];
    return { ...c, overrides };
  });
  return { ...doc, tokenCollections };
}

/** Removes an extension (its overrides go with it). */
export function removeExtension(doc: DesignDoc, ext: string): DesignDoc {
  const list = (doc.tokenCollections ?? []).filter((c) => c.id !== ext);
  const extended = Object.fromEntries(Object.entries(doc.extended ?? {}).filter(([, e]) => e !== ext));
  const { tokenCollections: _l, extended: _e, ...rest } = doc;
  return { ...rest, ...(list.length && { tokenCollections: list }), ...(Object.keys(extended).length && { extended }) };
}

/** Widths of every page with breakpoints and of its breakpoints, smallest first (`modes::breakpoint_widths`). */
export function breakpointWidths(doc: DesignDoc): number[] {
  const out = new Set<number>();
  for (const n of doc.nodes) {
    if (n.type !== 'frame' || n.component || n.generated || !n.breakpoints?.length) continue;
    for (const w of [...n.breakpoints.map((b) => b.width), n.width]) if (Number.isFinite(w)) out.add(w);
  }
  return [...out].sort((a, b) => a - b);
}

/** A viewport-width collection's starts from the breakpoints: the first mode from 0, each next from the next larger layout. */
export function viewportFromBreakpoints(doc: DesignDoc, c: TokenCollection): Record<string, number> | string {
  const widths = breakpointWidths(doc);
  if (widths.length < c.modes.length) return `모드 ${c.modes.length}개에 맞출 브레이크포인트 너비가 ${widths.length}개뿐이에요`;
  return Object.fromEntries(c.modes.map((m, i) => [m, i === 0 ? 0 : widths[i]]));
}
