import { rust } from './core';
import type { DesignDoc } from './doc';
import type { Token, TokenCollection, TokenValue } from './tokens';
import { putModeValue } from './tokens';

/**
 * Edits of token collections and modes the design panel makes. The rules are the Rust core's (src-tauri/wasm/src/ops/
 * tokens.rs on `modes.rs`): the first mode in `value`, the color collection's dark in `dark`, other modes in `values`.
 * A document that only uses light and dark keeps its shape. Only the mode part of the document goes to the core.
 */

type ModePart = Pick<DesignDoc, 'tokens' | 'theme' | 'tokenCollections' | 'modes' | 'extended'>;
const KEYS = ['tokens', 'theme', 'tokenCollections', 'modes', 'extended'] as const;

/** Runs a mode edit of the core and puts the changed mode part back into the document. */
function edit(doc: DesignDoc, op: string, args: object): DesignDoc {
  const part: ModePart = {};
  for (const k of KEYS) if (doc[k] !== undefined) (part as Record<string, unknown>)[k] = doc[k];
  const next = rust<ModePart>(op, { doc: part, ...args });
  const out: DesignDoc = { ...doc };
  for (const k of KEYS) {
    if (next[k] === undefined) delete out[k];
    // Unchanged parts stay the same objects, so what depends on them stays put.
    else if (JSON.stringify(next[k]) !== JSON.stringify(doc[k])) (out as unknown as Record<string, unknown>)[k] = next[k];
  }
  return out;
}

let presets: TokenCollection[] | undefined;
/** Ready-made collections people add from the panel. */
export const modePresets = (): TokenCollection[] => (presets ??= rust<TokenCollection[]>('mode_presets', {}));

/** Sets one mode's value of a token; `undefined` removes it so the mode shows the first mode's value. */
export const setModeValue = (t: Token, c: TokenCollection, mode: string, v: TokenValue | undefined): Token => putModeValue(t, c, mode, v);

/** Moves a token to another collection, dropping values of modes that collection does not have. */
export const moveToken = (t: Token, to: TokenCollection): Token => rust('move_token', { token: t, to });

/** The document with a collection added or replaced. The implicit color collection becomes listed when changed. */
export const putCollection = (doc: DesignDoc, c: TokenCollection): DesignDoc => edit(doc, 'put_collection', { collection: c });

/** The document without a collection that no token is in. */
export const removeCollection = (doc: DesignDoc, id: string): DesignDoc => edit(doc, 'remove_collection', { id });

/** Picks the shown mode of a collection; color is `theme`. */
export const selectMode = (doc: DesignDoc, collection: string, mode: string): DesignDoc => edit(doc, 'select_mode', { collection, mode });

/** A mode name that is not taken in the collection yet. */
export const freeModeName = (c: TokenCollection, wanted: string): string => rust('free_id', { name: wanted, fallback: 'mode', taken: c.modes });

/** Picks the extension shown for a collection (`null` shows the collection itself). */
export const pickExtension = (doc: DesignDoc, root: string, ext: string | null): DesignDoc => edit(doc, 'pick_extension', { root, ext });

/** Adds an extension of a collection, shown right away; its id comes from the name. */
export const addExtension = (doc: DesignDoc, parent: string, name: string): DesignDoc => edit(doc, 'add_extension', { parent, name });

/** Sets (or with `undefined` takes back) an extension's override of one token in one mode. */
export const setOverride = (doc: DesignDoc, ext: string, token: string, mode: string, v: TokenValue | undefined): DesignDoc =>
  edit(doc, 'set_override', { ext, token, mode, value: v ?? null });

/** Removes an extension (its overrides go with it). */
export const removeExtension = (doc: DesignDoc, ext: string): DesignDoc => edit(doc, 'remove_extension', { ext });

/** What the breakpoint rules read of the top-level frames. */
const frames = (doc: DesignDoc) => ({
  nodes: doc.nodes.map((n) => ({
    type: n.type,
    component: n.component,
    generated: n.generated,
    width: n.width,
    breakpoints: n.breakpoints?.map((b) => ({ width: b.width })),
  })),
});

/** Widths of every page with breakpoints and of its breakpoints, smallest first (`modes::breakpoint_widths`). */
export const breakpointWidths = (doc: DesignDoc): number[] => rust('breakpoint_widths', { doc: frames(doc) });

/** A viewport-width collection's starts from the breakpoints: the first mode from 0, each next from the next larger layout. */
export function viewportFromBreakpoints(doc: DesignDoc, c: TokenCollection): Record<string, number> | string {
  try {
    return rust('viewport_from_breakpoints', { doc: frames(doc), modes: c.modes });
  } catch (e) {
    return (e as Error).message;
  }
}
