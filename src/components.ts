import { rust, rustEdit } from './core';
import { layersOf } from './doc';
import type { ComponentProp, DesignDoc, DesignNode, Interaction, VariantValues } from './doc';

/**
 * A main component with variant properties is a component set: the main is one variant and each entry of
 * `variants` another, each identified by its combination of property values.
 */
export const variantProps = (main: DesignNode | undefined): ComponentProp[] => (main?.props ?? []).filter((p) => p.type === 'variant');
export const isComponentSet = (main: DesignNode | undefined) => variantProps(main).length > 0;

/** The main's own combination; a property it leaves out takes its first value. */
export function mainValues(main: DesignNode): VariantValues {
  return Object.fromEntries(variantProps(main).map((p) => [p.name, main.values?.[p.name] ?? p.values![0]]));
}

/** A full combination: `values` with every property it leaves out taken from the main. */
export const fill = (main: DesignNode, values: VariantValues | undefined): VariantValues => {
  const own = mainValues(main);
  return Object.fromEntries(Object.keys(own).map((k) => [k, values?.[k] ?? own[k]]));
};

/** Variant id or null for the main, with its full combination, in canvas order. */
export function setEntries(main: DesignNode): { id: string | null; values: VariantValues }[] {
  return [{ id: null, values: mainValues(main) }, ...(main.variants ?? []).map((v) => ({ id: v.id, values: fill(main, v.values) }))];
}

export const valuesLabel = (values: VariantValues): string => rust('values_label', { values });

/** "Size=Large, State=Hover" for a variant, or for the main when `variantId` is null. */
export function variantLabel(main: DesignNode, variantId: string | null): string {
  const entry = setEntries(main).find((e) => e.id === variantId);
  return entry && Object.keys(entry.values).length ? valuesLabel(entry.values) : (main.name ?? main.id);
}

/** The variant showing `wanted`, or the closest one (most matching properties, earliest first) when none matches. */
export function matchVariant(main: DesignNode, wanted: VariantValues): { id: string | null; exact: boolean } {
  const target = fill(main, wanted);
  let best = { id: null as string | null, score: -1 };
  for (const e of setEntries(main)) {
    const score = Object.keys(target).filter((k) => e.values[k] === target[k]).length;
    if (score > best.score) best = { id: e.id, score };
  }
  return { id: best.id, exact: best.score === Object.keys(target).length };
}

/** The combination an instance asks for: its `values`, or those of the variant it names. */
export function wantedValues(main: DesignNode, inst: Pick<DesignNode, 'values' | 'variant'>): VariantValues {
  if (inst.values) return fill(main, inst.values);
  const v = main.variants?.find((x) => x.id === inst.variant);
  return fill(main, v?.values);
}

/** Which variant an instance shows, by id (undefined for the main itself). */
export function shownVariant(main: DesignNode, inst: Pick<DesignNode, 'values' | 'variant'>): string | undefined {
  if (!inst.values && inst.variant && main.variants?.some((v) => v.id === inst.variant)) return inst.variant;
  return matchVariant(main, wantedValues(main, inst)).id ?? undefined;
}

/** The variant an instance switches to while hovered, or undefined when it has none. */
export function hoverTarget(main: DesignNode, inst: DesignNode): string | undefined {
  const hover = inst.hoverVariant ?? main.hoverVariant;
  if (hover === undefined) return;
  if (typeof hover === 'string') return main.variants?.some((v) => v.id === hover) ? hover : undefined;
  const m = matchVariant(main, { ...wantedValues(main, inst), ...hover });
  return m.exact ? (m.id ?? undefined) : undefined;
}

/** The variant `ref` leads to from `from`: a fixed id, or `from`'s values with `ref`'s changes; undefined when none matches exactly. */
function targetOf(main: DesignNode, from: string | null, ref: string | VariantValues): string | null | undefined {
  if (typeof ref === 'string') return main.variants?.some((v) => v.id === ref) ? ref : undefined;
  const values = setEntries(main).find((e) => e.id === from)?.values;
  const m = matchVariant(main, { ...values, ...ref });
  return m.exact ? m.id : undefined;
}

function isAt(main: DesignNode, state: string | null, from: string | VariantValues | undefined): boolean {
  if (from === undefined) return true;
  if (typeof from === 'string') return state === from;
  const values = setEntries(main).find((e) => e.id === state)?.values ?? {};
  return Object.entries(from).every(([k, v]) => values[k] === v);
}

/** The interactions an instance uses: its own, or its main's. */
export const interactionsOf = (main: DesignNode, inst: DesignNode): Interaction[] => inst.interactions ?? main.interactions ?? [];

/**
 * Every variant an instance can reach through its interactions, starting with the one it shows, and for each
 * interaction which state leads to which. At most 24 states.
 */
export function reachableStates(
  main: DesignNode,
  inst: DesignNode,
): { states: (string | null)[]; moves: { ix: Interaction; go: Record<number, number> }[] } | undefined {
  const list = interactionsOf(main, inst).filter((ix) => ix && typeof ix === 'object');
  if (!list.length) return;
  const states: (string | null)[] = [shownVariant(main, inst) ?? null];
  const moves = list.map((ix) => ({ ix, go: {} as Record<number, number> }));
  for (let i = 0; i < states.length && states.length <= 24; i++) {
    for (const move of moves) {
      if (move.ix.to === undefined || !isAt(main, states[i], move.ix.from)) continue;
      const to = targetOf(main, states[i], move.ix.to);
      if (to === undefined || to === states[i]) continue;
      let j = states.indexOf(to);
      if (j < 0) j = states.push(to) - 1;
      move.go[i] = j;
    }
  }
  return { states, moves };
}

/** Column and row of each set entry: columns follow the first property's values, rows the other properties'. */
export function setGrid(main: DesignNode): Map<string | null, { col: number; row: number }> {
  const props = variantProps(main);
  const entries = setEntries(main);
  const out = new Map<string | null, { col: number; row: number }>();
  if (!props.length) {
    entries.forEach((e, i) => out.set(e.id, { col: i, row: 0 }));
    return out;
  }
  const [first, ...rest] = props;
  const rowKey = (v: VariantValues) => rest.map((p) => String(p.values!.indexOf(v[p.name])).padStart(4, '0')).join('.');
  const rows = [...new Set(entries.map((e) => rowKey(e.values)))].sort();
  for (const e of entries) out.set(e.id, { col: Math.max(0, first.values!.indexOf(e.values[first.name])), row: rows.indexOf(rowKey(e.values)) });
  return out;
}

/** Runs a component edit of the core; a refusal comes back as `error` with the document unchanged. */
function edit(doc: DesignDoc, op: string, args: object): { doc: DesignDoc; id?: string; error?: string } {
  try {
    return rustEdit<DesignDoc, { doc: DesignDoc; id?: string }>(doc, op, args);
  } catch (e) {
    return { doc, error: (e as Error).message };
  }
}

let presets: string[] | undefined;
/** Values a new `State` variant takes first. */
export const variantPresets = (): string[] => (presets ??= rust<string[]>('variant_presets', {}));

/**
 * Adds a variant that copies `fromId` (a variant, or the main when null), with a new value of the first
 * property so its combination is unique. A component without variant properties first gets one.
 */
export function addVariant(doc: DesignDoc, mainId: string, fromId: string | null = null): { doc: DesignDoc; id: string } {
  const out = edit(doc, 'add_variant', { mainId, fromId });
  return { doc: out.doc, id: out.id ?? '' };
}

/** Removes a variant; instances that named it by id go back to the main's look. */
export const removeVariant = (doc: DesignDoc, mainId: string, variantId: string): DesignDoc => edit(doc, 'remove_variant', { mainId, variantId }).doc;

/**
 * Gives the main (`variantId` null) or a variant new property values; values a property lacks are added to it, and
 * values nothing uses any more are dropped. Refused when another variant already has that combination.
 */
export const setVariantValues = (doc: DesignDoc, mainId: string, variantId: string | null, change: VariantValues): { doc: DesignDoc; error?: string } =>
  edit(doc, 'set_variant_values', { mainId, variantId, change });

/** Layers of a main component a property of `type` can be bound to. */
export function bindableLayers(main: DesignNode, type: ComponentProp['type']): DesignNode[] {
  const all = layersOf(main);
  switch (type) {
    case 'text':
      return all.filter((n) => n.type === 'text');
    case 'swap':
      return all.filter((n) => n.type === 'instance');
    case 'slot':
      return all.filter((n) => n.type === 'frame');
    case 'variant':
      return [];
    default:
      return all;
  }
}

let labels: Record<ComponentProp['type'], string> | undefined;
/** Names of the property types, as the panel shows them. */
export const propLabels = (): Record<ComponentProp['type'], string> => (labels ??= rust<Record<ComponentProp['type'], string>>('prop_labels', {}));

/** Adds a property, bound to `layerId` or to the first layer of the right kind no property uses yet. */
export const addProp = (doc: DesignDoc, mainId: string, type: ComponentProp['type'], layerId?: string): { doc: DesignDoc; id?: string } =>
  edit(doc, 'add_prop', { mainId, type, layerId });

export const renameProp = (doc: DesignDoc, mainId: string, propId: string, name: string): { doc: DesignDoc; error?: string } =>
  edit(doc, 'rename_prop', { mainId, propId, name });

export const renameValue = (doc: DesignDoc, mainId: string, propId: string, from: string, to: string): { doc: DesignDoc; error?: string } =>
  edit(doc, 'rename_value', { mainId, propId, from, to });

/** Moves a value one place earlier or later; the first value is the default for missing properties. */
export const moveValue = (doc: DesignDoc, mainId: string, propId: string, value: string, delta: number): DesignDoc =>
  edit(doc, 'move_value', { mainId, propId, value, delta }).doc;

/** Removes a property. A variant property can go only if every variant stays unique without it. */
export const removeProp = (doc: DesignDoc, mainId: string, propId: string): { doc: DesignDoc; error?: string } => edit(doc, 'remove_prop', { mainId, propId });

/** Slot layer a slot child goes in: its own `slot`, or the main's first slot. */
export const slotOf = (main: DesignNode, child: DesignNode) => child.slot ?? main.props?.find((p) => p.type === 'slot')?.layer;

/** An instance without the content of one slot. */
export const withoutSlot = (inst: DesignNode, slotLayer: string, main: DesignNode): DesignNode =>
  rustEdit<{ inst: DesignNode; main: DesignNode }, { doc: { inst: DesignNode; main: DesignNode } }>({ inst, main }, 'without_slot', { slotLayer }).doc.inst;

/** The instance layer inside `main` with this id, for swap properties and exposed nested instances. */
export const nestedInstance = (main: DesignNode, layerId: string) => layersOf(main).find((l) => l.id === layerId && l.type === 'instance');
