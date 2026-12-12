import type { DesignDoc } from './doc';
import { COLOR, collectionOf, collectionsOf } from './tokens';
import type { Token, TokenCollection, TokenValue } from './tokens';

/**
 * Edits of token collections and modes the design panel makes, written the way the format keeps them (the Rust
 * core's `library/token_modes.rs` makes the same edits for the MCP tools): the first mode in `value`, the color
 * collection's dark in `dark`, other modes in `values`. A document that only uses light and dark keeps its shape.
 */

/** Ready-made collections people add from the panel. */
export const PRESETS: TokenCollection[] = [
  { id: 'text-scale', name: '글자 배율', modes: ['default', 'large'] },
  { id: 'motion', name: '모션', modes: ['default', 'reduced'], media: { reduced: '(prefers-reduced-motion: reduce)' } },
  { id: 'brand', name: '브랜드', modes: ['a', 'b'] },
];

/** Sets one mode's value of a token; `undefined` removes it so the mode shows the first mode's value. */
export function setModeValue(t: Token, c: TokenCollection, mode: string, v: TokenValue | undefined): Token {
  if (mode === c.modes[0]) return v === undefined ? t : { ...t, value: v };
  const next: Token = { ...t };
  if (c.id === COLOR && mode === 'dark' && t.values?.dark === undefined) {
    if (v === undefined) delete next.dark;
    else next.dark = v;
    return next;
  }
  const values = { ...t.values };
  if (v === undefined) delete values[mode];
  else values[mode] = v;
  if (Object.keys(values).length) next.values = values;
  else delete next.values;
  return next;
}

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
