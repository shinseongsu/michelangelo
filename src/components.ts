import { findNode, layersOf, newId, updateNodes } from './doc';
import type { ComponentProp, ComponentVariant, DesignDoc, DesignNode, Interaction, VariantValues } from './doc';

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

export const valuesLabel = (values: VariantValues) =>
  Object.entries(values)
    .map(([k, v]) => `${k}=${v}`)
    .join(', ');

/** "Size=Large, State=Hover" for a variant, or for the main when `variantId` is null. */
export function variantLabel(main: DesignNode, variantId: string | null): string {
  const entry = setEntries(main).find((e) => e.id === variantId);
  return entry && Object.keys(entry.values).length ? valuesLabel(entry.values) : (main.name ?? main.id);
}

const sameCombo = (a: VariantValues, b: VariantValues) => Object.keys(a).every((k) => a[k] === b[k]);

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

const updateMain = (doc: DesignDoc, mainId: string, fn: (n: DesignNode) => DesignNode): DesignDoc => ({ ...doc, nodes: updateNodes(doc.nodes, [mainId], fn) });

const uniqueName = (taken: string[], base: string) => {
  if (!taken.includes(base)) return base;
  let i = 2;
  while (taken.includes(`${base} ${i}`)) i++;
  return `${base} ${i}`;
};

export const VARIANT_PRESETS = ['Hover', 'Pressed'];

/** A value of `prop` no variant uses yet, for a new variant. */
function freshValue(main: DesignNode, prop: ComponentProp): string {
  const used = prop.values ?? [];
  if (prop.name === 'State') {
    const preset = VARIANT_PRESETS.find((p) => !used.includes(p));
    if (preset) return preset;
  }
  let i = used.length + 1;
  while (used.includes(`Variant${i}`)) i++;
  return `Variant${i}`;
}

/**
 * Adds a variant that copies `fromId` (a variant, or the main when null), with a new value of the first
 * property so its combination is unique. A component without variant properties first gets one.
 */
export function addVariant(doc: DesignDoc, mainId: string, fromId: string | null = null): { doc: DesignDoc; id: string } {
  let current = doc;
  if (!isComponentSet(findNode(current.nodes, mainId))) current = addProp(current, mainId, 'variant').doc;
  const main = findNode(current.nodes, mainId)!;
  const [first] = variantProps(main);
  const value = freshValue(main, first);
  const from = main.variants?.find((v) => v.id === fromId);
  const values = { ...fill(main, from?.values ?? main.values), [first.name]: value };
  const variant: ComponentVariant = { id: newId('variant'), values, overrides: structuredClone(from?.overrides ?? {}) };
  return {
    doc: updateMain(current, mainId, (n) => ({
      ...n,
      props: n.props!.map((p) => (p.id === first.id ? { ...p, values: [...p.values!, value] } : p)),
      variants: [...(n.variants ?? []), variant],
    })),
    id: variant.id,
  };
}

/** Removes a variant; instances that named it by id go back to the main's look. */
export function removeVariant(doc: DesignDoc, mainId: string, variantId: string): DesignDoc {
  const clear = (n: DesignNode): DesignNode => {
    const next = { ...n, children: n.children?.map(clear) };
    if (n.id === mainId) next.variants = n.variants?.filter((v) => v.id !== variantId);
    if (n.id === mainId || n.componentId === mainId) {
      if (n.variant === variantId) delete next.variant;
      if (n.hoverVariant === variantId) delete next.hoverVariant;
      if (n.interactions?.some((ix) => ix.to === variantId || ix.from === variantId)) {
        next.interactions = n.interactions.filter((ix) => ix.to !== variantId && ix.from !== variantId);
      }
    }
    if (!next.children) delete next.children;
    return next;
  };
  return { ...doc, nodes: doc.nodes.map(clear) };
}

/**
 * Gives the main (`variantId` null) or a variant new property values; values a property lacks are added to it.
 * Refused when another variant already has that combination.
 */
export function setVariantValues(doc: DesignDoc, mainId: string, variantId: string | null, change: VariantValues): { doc: DesignDoc; error?: string } {
  const main = findNode(doc.nodes, mainId);
  if (!main) return { doc };
  const entry = setEntries(main).find((e) => e.id === variantId);
  if (!entry) return { doc };
  const next = { ...entry.values, ...change };
  const clash = setEntries(main).find((e) => e.id !== variantId && sameCombo(e.values, next));
  if (clash) return { doc, error: `${valuesLabel(next)} 조합은 이미 있습니다` };
  const updated = updateMain(doc, mainId, (n) => {
    const props = n.props!.map((p) =>
      p.type === 'variant' && change[p.name] !== undefined && !p.values!.includes(change[p.name]) ? { ...p, values: [...p.values!, change[p.name]] } : p,
    );
    const out = { ...n, props };
    if (variantId === null) out.values = next;
    else out.variants = n.variants!.map((v) => (v.id === variantId ? { ...v, values: next } : v));
    return out;
  });
  return { doc: pruneValues(updated, mainId) };
}

/** As in Figma, a property's values are the ones in use: a value no variant, instance, or hover choice uses is dropped. */
function pruneValues(doc: DesignDoc, mainId: string): DesignDoc {
  const main = findNode(doc.nodes, mainId)!;
  const used = new Set(setEntries(main).flatMap((e) => Object.entries(e.values).map(([k, v]) => `${k}=${v}`)));
  const note = (v: unknown) => {
    if (v && typeof v === 'object') for (const [k, x] of Object.entries(v)) used.add(`${k}=${x}`);
  };
  note(main.hoverVariant);
  const noteIx = (n: DesignNode) =>
    n.interactions?.forEach((ix) => {
      note(ix.to);
      note(ix.from);
    });
  noteIx(main);
  const walk = (list: DesignNode[]) =>
    list.forEach((n) => {
      if (n.componentId === mainId) {
        note(n.values);
        note(n.hoverVariant);
        noteIx(n);
      }
      for (const o of Object.values(n.overrides ?? {})) note(o.values);
      if (n.children) walk(n.children);
    });
  walk(doc.nodes);
  const own = mainValues(main);
  return updateMain(doc, mainId, (n) => ({
    ...n,
    // The main's own values are written out, so dropping a first value never changes which one it shows.
    values: own,
    props: n.props!.map((p) => (p.type === 'variant' ? { ...p, values: p.values!.filter((v) => used.has(`${p.name}=${v}`)) } : p)),
  }));
}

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

export const PROP_LABELS: Record<ComponentProp['type'], string> = {
  variant: '베리언트',
  text: '텍스트',
  boolean: '불리언',
  swap: '인스턴스 교체',
  slot: '슬롯',
};

/** Adds a property, bound to `layerId` or to the first layer of the right kind no property uses yet. */
export function addProp(doc: DesignDoc, mainId: string, type: ComponentProp['type'], layerId?: string): { doc: DesignDoc; id?: string } {
  const main = findNode(doc.nodes, mainId);
  if (!main) return { doc };
  const names = (main.props ?? []).map((p) => p.name);
  const id = newId('prop');
  let prop: ComponentProp;
  if (type === 'variant') {
    prop = { id, name: uniqueName(names, `Property ${variantProps(main).length + 1}`), type, values: ['Default'] };
  } else {
    const layers = bindableLayers(main, type);
    const used = new Set((main.props ?? []).filter((p) => p.type === type).map((p) => p.layer));
    const layer = layers.find((l) => l.id === layerId) ?? layers.find((l) => !used.has(l.id)) ?? layers[0];
    if (!layer) return { doc };
    prop = { id, name: uniqueName(names, layer.name ?? PROP_LABELS[type]), type, layer: layer.id };
  }
  return { doc: updateMain(doc, mainId, (n) => ({ ...n, props: [...(n.props ?? []), prop] })), id };
}

/** Every stored set of values that picks from `mainId`'s variant properties, rewritten by `fn`. */
function rewriteValues(doc: DesignDoc, mainId: string, fn: (v: VariantValues) => VariantValues): DesignDoc {
  const fix = (v: VariantValues | undefined) => v && fn(v);
  const ref = <T>(r: T) => (r && typeof r === 'object' ? fn(r as VariantValues) : r);
  const fixIx = (list: Interaction[] | undefined) =>
    list?.map((ix) => ({ ...ix, ...(ix.from !== undefined && { from: ref(ix.from) }), ...(ix.to !== undefined && { to: ref(ix.to) }) }));
  const go = (n: DesignNode): DesignNode => {
    let next = n.children ? { ...n, children: n.children.map(go) } : n;
    if (n.id === mainId) {
      next = { ...next, values: fix(n.values), variants: n.variants?.map((v) => ({ ...v, values: fix(v.values) })) };
      if (typeof n.hoverVariant === 'object') next.hoverVariant = fn(n.hoverVariant);
      if (n.interactions) next.interactions = fixIx(n.interactions);
    }
    if (n.type === 'instance' && n.componentId === mainId) {
      next = { ...next, values: fix(n.values) };
      if (typeof n.hoverVariant === 'object') next.hoverVariant = fn(n.hoverVariant);
      if (n.interactions) next.interactions = fixIx(n.interactions);
    }
    if (next.values === undefined) delete next.values;
    return next;
  };
  return { ...doc, nodes: doc.nodes.map(go) };
}

export function renameProp(doc: DesignDoc, mainId: string, propId: string, name: string): { doc: DesignDoc; error?: string } {
  const main = findNode(doc.nodes, mainId);
  const prop = main?.props?.find((p) => p.id === propId);
  if (!main || !prop || !name || name === prop.name) return { doc };
  if (main.props!.some((p) => p.name === name)) return { doc, error: `"${name}" 속성이 이미 있습니다` };
  let next = updateMain(doc, mainId, (n) => ({ ...n, props: n.props!.map((p) => (p.id === propId ? { ...p, name } : p)) }));
  if (prop.type === 'variant') {
    next = rewriteValues(next, mainId, (v) => Object.fromEntries(Object.entries(v).map(([k, x]) => [k === prop.name ? name : k, x])));
  }
  return { doc: next };
}

export function renameValue(doc: DesignDoc, mainId: string, propId: string, from: string, to: string): { doc: DesignDoc; error?: string } {
  const prop = findNode(doc.nodes, mainId)?.props?.find((p) => p.id === propId);
  if (!prop || !to || from === to) return { doc };
  if (prop.values!.includes(to)) return { doc, error: `"${to}" 값이 이미 있습니다` };
  const next = updateMain(doc, mainId, (n) => ({
    ...n,
    props: n.props!.map((p) => (p.id === propId ? { ...p, values: p.values!.map((v) => (v === from ? to : v)) } : p)),
  }));
  return { doc: rewriteValues(next, mainId, (v) => (v[prop.name] === from ? { ...v, [prop.name]: to } : v)) };
}

/** Moves a value one place earlier or later; the first value is the default for missing properties. */
export function moveValue(doc: DesignDoc, mainId: string, propId: string, value: string, delta: number): DesignDoc {
  const main = findNode(doc.nodes, mainId);
  const prop = main?.props?.find((p) => p.id === propId);
  if (!main || !prop) return doc;
  const list = [...prop.values!];
  const i = list.indexOf(value);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= list.length) return doc;
  [list[i], list[j]] = [list[j], list[i]];
  // The main keeps the values it showed, even if its first value changes.
  const own = mainValues(main);
  return updateMain(doc, mainId, (n) => ({ ...n, values: own, props: n.props!.map((p) => (p.id === propId ? { ...p, values: list } : p)) }));
}

/** Removes a property. A variant property can go only if every variant stays unique without it. */
export function removeProp(doc: DesignDoc, mainId: string, propId: string): { doc: DesignDoc; error?: string } {
  const main = findNode(doc.nodes, mainId);
  const prop = main?.props?.find((p) => p.id === propId);
  if (!main || !prop) return { doc };
  let next = updateMain(doc, mainId, (n) => ({ ...n, props: n.props!.filter((p) => p.id !== propId) }));
  if (prop.type === 'variant') {
    const left = setEntries(main).map((e) => valuesLabel(Object.fromEntries(Object.entries(e.values).filter(([k]) => k !== prop.name))));
    if (new Set(left).size !== left.length) return { doc, error: `${prop.name}을 지우면 같은 조합의 베리언트가 생깁니다` };
    const drop = (v: VariantValues) => Object.fromEntries(Object.entries(v).filter(([k]) => k !== prop.name));
    next = rewriteValues(next, mainId, drop);
    // Without variant properties the variants cannot be told apart; the last property takes them with it.
    if (!isComponentSet(findNode(next.nodes, mainId))) {
      next = updateMain(next, mainId, ({ variants: _v, values: _x, hoverVariant: _h, interactions: _i, ...n }) => n);
      next = {
        ...next,
        nodes: updateNodes(next.nodes, instancesOf(next.nodes, mainId), ({ variant: _v, values: _x, hoverVariant: _h, interactions: _i, ...n }) => n),
      };
    }
  }
  if (prop.type === 'slot') {
    next = { ...next, nodes: updateNodes(next.nodes, instancesOf(next.nodes, mainId), (n) => withoutSlot(n, prop.layer!, main)) };
  }
  return { doc: next };
}

export function instancesOf(nodes: DesignNode[], mainId: string): string[] {
  const out: string[] = [];
  const walk = (list: DesignNode[]) =>
    list.forEach((n) => {
      if (n.type === 'instance' && n.componentId === mainId) out.push(n.id);
      if (n.children) walk(n.children);
    });
  walk(nodes);
  return out;
}

/** Slot layer a slot child goes in: its own `slot`, or the main's first slot. */
export const slotOf = (main: DesignNode, child: DesignNode) => child.slot ?? main.props?.find((p) => p.type === 'slot')?.layer;

export function withoutSlot(inst: DesignNode, slotLayer: string, main: DesignNode): DesignNode {
  const { children: _old, ...rest } = inst;
  const children = (inst.children ?? []).filter((c) => slotOf(main, c) !== slotLayer);
  return children.length ? { ...rest, children } : rest;
}

/** The instance layer inside `main` with this id, for swap properties and exposed nested instances. */
export const nestedInstance = (main: DesignNode, layerId: string) => layersOf(main).find((l) => l.id === layerId && l.type === 'instance');
