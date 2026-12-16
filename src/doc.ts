import type { APPEAR_PRESETS, APPEAR_TRIGGERS, INTERACTION_TRIGGERS, PAGE_TRANSITIONS } from './motion';
import type { Theme, Token, TokenCollection } from './tokens';

export type NodeType = 'frame' | 'rectangle' | 'ellipse' | 'text' | 'image' | 'video' | 'lottie' | 'rive' | 'instance';
export type Sizing = 'fixed' | 'hug' | 'fill';

export interface Layout {
  direction: 'row' | 'column' | 'grid';
  gap: number;
  padding: number;
  align: 'start' | 'center' | 'end';
  justify: 'start' | 'center' | 'end' | 'between';
  /** For `grid`: the number of equal columns, 1–100 (3 when left out). */
  columns?: number;
  /** For `row` and `column`: children flow onto new lines when they run out of room. */
  wrap?: boolean;
  /** Space between lines (grid rows or wrapped lines); `gap` when left out. */
  rowGap?: number;
  /** Per-side padding; `padding` when left out. */
  paddingTop?: number;
  paddingRight?: number;
  paddingBottom?: number;
  paddingLeft?: number;
}

/** A named curve, or cubic-bezier control points `[x1, y1, x2, y2]`. */
export type Ease = 'linear' | 'easeIn' | 'easeOut' | 'easeInOut' | [number, number, number, number];

/**
 * How a change animates. A spring is either physical (`stiffness`, `damping`, `mass`) or time-based (`duration`, `bounce`).
 * Durations and delays are in milliseconds.
 */
export interface Transition {
  type: 'spring' | 'ease' | 'instant';
  stiffness?: number;
  damping?: number;
  mass?: number;
  bounce?: number;
  duration?: number;
  ease?: Ease;
  delay?: number;
}

/** A layer's look relative to its design: offsets in px, rotations and skew in degrees. */
export interface MotionValues {
  opacity?: number;
  x?: number;
  y?: number;
  scale?: number;
  rotate?: number;
  rotateX?: number;
  rotateY?: number;
  skew?: number;
}

/** Hover and press effects. */
export interface Hover {
  scale?: number;
  opacity?: number;
  x?: number;
  y?: number;
  rotate?: number;
  background?: string;
  boxShadow?: string;
  transition?: Transition;
}

/**
 * Appear effect. The values are the starting state, and the layer animates to its design. `scroll` is the older
 * name of `inView`. `scrollDown`/`scrollUp` instead keep the design and move to the values while the page scrolls that way.
 */
export interface Appear extends MotionValues {
  trigger: (typeof APPEAR_TRIGGERS)[number];
  preset?: (typeof APPEAR_PRESETS)[number];
  duration?: number;
  delay?: number;
  /** inView: share of the layer that must be visible, 0 to 1. */
  threshold?: number;
  /** inView: px the layer must be inside the bottom edge of the window. */
  offset?: number;
  /** inView: play again each time the layer enters, going to `exit` (or the starting state) when it leaves. */
  replay?: boolean;
  exit?: MotionValues;
  transition?: Transition;
}

export interface Loop {
  type?: 'loop' | 'mirror';
  to: MotionValues;
  transition?: Transition;
}

/** Scrubs from `from` to `to` as the page scrolls; `layer` progress runs from entering the window (0) to leaving it (1). */
export interface ScrollTransform {
  trigger?: 'layer' | 'page';
  /** `layer`: progress 0 to 1; `page`: scroll position in px. */
  start?: number;
  end?: number;
  from: MotionValues;
  to: MotionValues;
}

export interface Ticker {
  /** px per second */
  speed?: number;
  direction?: 'left' | 'right' | 'up' | 'down';
  gap?: number;
  /** px per second while the pointer is over the ticker; 0 pauses it. */
  hoverSpeed?: number;
}

export interface TextEffect {
  split?: 'char' | 'word' | 'line';
  /** ms between pieces */
  stagger?: number;
  trigger?: 'load' | 'inView';
  initial?: MotionValues;
  transition?: Transition;
  replay?: boolean;
}

export interface PageTransition {
  type: (typeof PAGE_TRANSITIONS)[number];
  transition?: Transition;
}

export interface Link {
  /** A page to open. */
  frame?: string;
  /** A layer of that page (or of this page) to scroll to. */
  section?: string;
  smooth?: boolean;
  /** px kept above the section, for a sticky nav. */
  offset?: number;
  url?: string;
  /** For `url`: false opens in the same tab. Defaults to true for web links. */
  newTab?: boolean;
  /** Opens this overlay frame. */
  overlay?: string;
  /** Closes the overlay this layer is in. */
  close?: boolean;
}

export interface OverlayOptions {
  placement?: 'center' | 'top' | 'bottom' | 'left' | 'right';
  backdrop?: string;
  closeOnBackdrop?: boolean;
  closeOnEsc?: boolean;
}

export type Position = 'relative' | 'absolute' | 'fixed' | 'sticky';
export interface Pin {
  top?: number;
  right?: number;
  bottom?: number;
  left?: number;
}

export type InteractionTrigger = (typeof INTERACTION_TRIGGERS)[number];

/** A variant change of a component instance, by variant id or by property values to change. */
export interface Interaction {
  on: InteractionTrigger;
  /** Only while the instance shows this variant. */
  from?: string | VariantValues;
  to?: string | VariantValues;
  /** tap: opens this overlay frame. */
  overlay?: string;
  /** delay: ms in `from` before going to `to`. */
  delay?: number;
  /** scroll: window scroll position in px past which `to` shows. */
  offset?: number;
  /** tap: a second tap goes back (default true). */
  toggle?: boolean;
  /** inView: go back when the instance leaves the window. */
  replay?: boolean;
  transition?: Transition;
}

/** Set only on the resolved view of an instance with interactions: how it looks in each reachable variant (0 is where it starts). */
export interface StateMachine {
  views: DesignNode[];
  moves: { ix: Interaction; go: Record<number, number> }[];
}

/**
 * Playback of a `video`, `lottie`, or `rive` layer. Everything is optional: media plays on its own, loops, and is muted.
 * `fit` defaults to `cover` for video and `contain` for Lottie and Rive.
 */
export interface Media {
  autoplay?: boolean;
  loop?: boolean;
  /** Video only. Browsers play video on their own only when it is muted. */
  muted?: boolean;
  /** Video only: the browser's play/pause bar. */
  controls?: boolean;
  fit?: 'cover' | 'contain' | 'fill';
  /** Video and Lottie: playback rate. */
  speed?: number;
  /** Video only: image shown before it plays. */
  poster?: string;
  /** Rive only: the artboard, state machine, or animation to play; the file's defaults when unset. */
  artboard?: string;
  stateMachine?: string;
  animation?: string;
}

/** Values that replace a node's own in one breakpoint or one component instance. `null` removes a value. */
export interface NodeOverride {
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  widthMode?: Sizing;
  heightMode?: Sizing;
  hidden?: boolean;
  text?: string;
  src?: string;
  style?: Record<string, string | number | null>;
  layout?: Layout | null;
  /** On a nested instance layer: the component it shows instead (instance swap). */
  componentId?: string;
  /** On a nested instance layer: its variant property values. */
  values?: VariantValues;
}

/** Variant property values keyed by property name, such as `{ "Size": "Large", "State": "Hover" }`. */
export type VariantValues = Record<string, string>;

export interface Breakpoint {
  id: string;
  name: string;
  width: number;
  overrides?: Record<string, NodeOverride>;
}

/** Another look of a main component, identified by its variant property values and stored as changes to the main's layers. */
export interface ComponentVariant {
  id: string;
  /** Properties left out take the main's value. */
  values?: VariantValues;
  /** Only in older files: a variant without `values` is read as one value of a "State" property. */
  name?: string;
  /** Keyed by the main's layer ids; the main's own id changes its root. */
  overrides?: Record<string, NodeOverride>;
}

export type PropType = 'variant' | 'text' | 'boolean' | 'swap' | 'slot';
export const PROP_TYPES: PropType[] = ['variant', 'text', 'boolean', 'swap', 'slot'];

/**
 * A control instances show. `variant` picks one of `values`; `text` edits a text layer; `boolean` shows or hides a layer;
 * `swap` changes the component of a nested instance layer; `slot` lets each instance put its own layers in a frame.
 */
export interface ComponentProp {
  id: string;
  name: string;
  type: PropType;
  /** Every type but `variant`: the layer inside the main it controls. */
  layer?: string;
  /** `variant` only: the possible values, in order. */
  values?: string[];
  /** `swap` and `slot`: components listed first in the picker. */
  preferred?: string[];
}

export interface DesignNode {
  id: string;
  type: NodeType;
  name?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  style?: Record<string, string | number>;
  text?: string;
  src?: string;
  /** For `video`, `lottie`, and `rive` layers: how they play. */
  media?: Media;
  children?: DesignNode[];
  hidden?: boolean;
  locked?: boolean;
  layout?: Layout;
  widthMode?: Sizing;
  heightMode?: Sizing;
  link?: Link;
  hover?: Hover;
  press?: Hover;
  appear?: Appear;
  loop?: Loop;
  scrollTransform?: ScrollTransform;
  /** Parallax: 1 scrolls with the page, 0.5 at half speed, 1.5 faster. */
  scrollSpeed?: number;
  /** For stacks: the children scroll endlessly. */
  ticker?: Ticker;
  /** For text: animates the text in pieces. */
  textEffect?: TextEffect;
  /** Stops forcing the position: `sticky` stays in a stack and sticks to `pin.top`; `fixed` stays put in the window. */
  position?: Position;
  pin?: Pin;
  /** A name for the layer as a link target; it becomes the URL hash. */
  scrollSection?: string;
  /** Top-level frames: an overlay (modal) opened by links, not a page. */
  overlay?: boolean | OverlayOptions;
  /** Top-level page frames: how the page comes in when a link opens it. */
  pageTransition?: PageTransition;
  /** For main components and instances: variant changes on tap, press, hover, delay, or scroll. */
  interactions?: Interaction[];
  /** For main components and instances: how variant changes animate when an interaction has no transition. */
  transition?: Transition;
  /** Marks a frame as a main component. */
  component?: boolean;
  /** Made from the design system (`token-palette`, `component-spec`): drawn on the canvas, not a site page. */
  generated?: string;
  /** On a spec sheet: the main component it was made from, and a hash of the sheet as made. */
  generatedFrom?: string;
  generatedHash?: string;
  /** Rule settings for this layer and what is inside it, such as `{ "token-color": "off" }` (and the 문구 점검 rules). */
  lint?: Record<string, unknown>;
  /** What a screen reader says for a link or button that shows only an icon. */
  ariaLabel?: string;
  /** For `instance` nodes: the main component's id. */
  componentId?: string;
  /** For `instance` nodes: changes to the main component's layers, keyed by layer id. */
  overrides?: Record<string, NodeOverride>;
  /** For main components: other looks instances can pick. */
  variants?: ComponentVariant[];
  /** For main components: the controls instances expose. */
  props?: ComponentProp[];
  /** For `instance` nodes: the variant shown, by id; the main itself when unset. `values` is the usual way to pick one. */
  variant?: string;
  /** For main components: its own variant property values. For instances: the values picked. Missing properties take the main's value. */
  values?: VariantValues;
  /** For main components and instances: the variant shown while the pointer is over an instance, by id or as the property values that change. */
  hoverVariant?: string | VariantValues;
  /** For main components: shown in the assets panel and the instance swap picker. */
  description?: string;
  /** For instance layers inside a main component: instances of that main show this instance's properties too. */
  expose?: boolean;
  /** For layers in an instance's `children`: the slot layer of the main they go in. */
  slot?: string;
  /** For top-level page frames: smaller layouts of the same page. */
  breakpoints?: Breakpoint[];
  /** For top-level nodes: the canvas page (`DesignDoc.pages` id) the node sits on; the first page when unset. */
  page?: string;
  /** Top-level frames: `ready` once a person reviewed it (검토 완료). */
  status?: 'ready';
  /** Top-level frames: the frame's hash when it was reviewed (see review.ts); a different hash now means it changed. */
  readyHash?: string;
  readyAt?: string;
  /** Top-level frames: who approved it (from a review request). */
  readyBy?: string;
  /** Main components: the code component it stands for (see the Rust core's `code` module). */
  code?: CodeConnection;
  /** Set only on the resolved view of an instance; never stored. */
  instanceOf?: string;
  /** Set only on the resolved view of an instance: how it looks while hovered. */
  hoverState?: DesignNode;
  /** Set only on the resolved view of an instance with interactions. */
  machine?: StateMachine;
}

/** A main component's code component: package, import, JSX tag, and how design properties map to code props. */
export interface CodeConnection {
  package?: string;
  import?: string;
  component?: string;
  default?: boolean;
  props?: Record<string, { prop: string; map?: Record<string, unknown> }>;
  fixed?: Record<string, unknown>;
  /** The code component's source file, relative to the project (for 코드와 맞춰 보기). */
  source?: string;
}

export interface DesignDoc {
  version: 2;
  nodes: DesignNode[];
  /** `user` (default) follows the visitor's reduced-motion setting, `ignore` always animates, `always` always reduces. */
  reducedMotion?: 'user' | 'ignore' | 'always';
  /** Default page transition for every page. */
  pageTransition?: PageTransition;
  /** Canvas pages, as in Figma's pages list. Each top-level node names its page with `page`. */
  pages?: CanvasPage[];
  /** Design values: each becomes the CSS variable `--token-<id>`. */
  tokens?: Token[];
  /** Which token values show: `dark` uses each token's `dark` value when it has one. The color collection's mode. */
  theme?: Theme;
  /** Token collections with their modes; without it, one `color` collection with light and dark. */
  tokenCollections?: TokenCollection[];
  /** The shown mode of each collection but color, by collection id. */
  modes?: Record<string, string>;
  /** The extended collection shown for a collection (`{ color: "brand-b" }`). */
  extended?: Record<string, string>;
  /** Review requests and their decisions (see the Rust core's `review::requests`). */
  reviews?: ReviewRequest[];
}

/** A review request: what to look at, who should, and every decision with who and when. */
export interface ReviewRequest {
  id: string;
  title: string;
  frames?: string[];
  branch?: string;
  requestedBy: string;
  requestedAt: string;
  reviewers: string[];
  message?: string;
  status: 'open' | 'approved' | 'changes' | 'closed';
  history: { by: string; at: string; decision: 'approve' | 'changes' | 'requested' | 'closed'; comment?: string }[];
}

/** A canvas page: a separate board of top-level nodes. Not the same thing as a site page (a top-level frame). */
export interface CanvasPage {
  id: string;
  name: string;
}

/** The document's canvas pages; a document without `pages` has one implicit page. */
export function canvasPages(doc: DesignDoc): CanvasPage[] {
  return doc.pages?.length ? doc.pages : [{ id: '', name: '페이지 1' }];
}

/** The canvas page a top-level node is on: its `page` when that page exists, otherwise the first page. */
export function pageOf(doc: DesignDoc, node: DesignNode): string {
  const pages = canvasPages(doc);
  return node.page !== undefined && pages.some((p) => p.id === node.page) ? node.page : pages[0].id;
}

/** The top-level nodes on one canvas page. */
export function nodesOnPage(doc: DesignDoc, pageId: string): DesignNode[] {
  return doc.nodes.filter((n) => pageOf(doc, n) === pageId);
}

/** Every layer inside a main component, without descending into instances' slot content. */
export function layersOf(main: DesignNode): DesignNode[] {
  const all: DesignNode[] = [];
  const walk = (list: DesignNode[]) =>
    list.forEach((n) => {
      all.push(n);
      if (n.type === 'frame' && n.children) walk(n.children);
    });
  walk(main.children ?? []);
  return all;
}

/**
 * Reading, migrating, and validating a design file is done by the Rust core (`michelangelo-core`): the app's
 * Tauri commands and the dev server hand the editor documents that already passed it.
 */

export const newId = (prefix: string) => `${prefix}-${crypto.randomUUID().slice(0, 8)}`;

/** Nodes from the root down to `id`, or undefined when it does not exist. */
export function findPath(nodes: DesignNode[], id: string): DesignNode[] | undefined {
  for (const node of nodes) {
    if (node.id === id) return [node];
    const rest = node.children && findPath(node.children, id);
    if (rest) return [node, ...rest];
  }
}

export const findNode = (nodes: DesignNode[], id: string) => findPath(nodes, id)?.at(-1);
export const parentOf = (nodes: DesignNode[], id: string) => findPath(nodes, id)?.at(-2);

/**
 * Applies `fn` to the listed nodes. Untouched nodes, and lists with no change, are returned as the same
 * objects, so the editor can skip re-rendering everything that did not change.
 */
export function updateNodes(nodes: DesignNode[], ids: Iterable<string>, fn: (n: DesignNode) => DesignNode): DesignNode[] {
  const set = new Set(ids);
  const go = (list: DesignNode[]): DesignNode[] => {
    let changed = false;
    const out = list.map((node) => {
      let next = set.has(node.id) ? fn(node) : node;
      if (next.children) {
        const children = go(next.children);
        if (children !== next.children) next = { ...next, children };
      }
      if (next !== node) changed = true;
      return next;
    });
    return changed ? out : list;
  };
  return go(nodes);
}

export function removeNodes(nodes: DesignNode[], ids: Iterable<string>): DesignNode[] {
  const set = new Set(ids);
  const go = (list: DesignNode[]): DesignNode[] => {
    let changed = false;
    const out: DesignNode[] = [];
    for (const n of list) {
      if (set.has(n.id)) {
        changed = true;
        continue;
      }
      const children = n.children && go(n.children);
      if (children !== n.children) changed = true;
      out.push(children !== n.children ? { ...n, children } : n);
    }
    return changed ? out : list;
  };
  return go(nodes);
}

export function insertNodes(nodes: DesignNode[], parentId: string | null, items: DesignNode[], index?: number): DesignNode[] {
  const place = (list: DesignNode[]) => {
    const at = index ?? list.length;
    return [...list.slice(0, at), ...items, ...list.slice(at)];
  };
  if (parentId === null) return place(nodes);
  return updateNodes(nodes, [parentId], (n) => ({ ...n, children: place(n.children ?? []) }));
}

/** Moves a node to `index` in the parent's children, counted as if the node were already removed. */
export function moveNode(nodes: DesignNode[], id: string, parentId: string | null, index: number, patch: Partial<DesignNode> = {}): DesignNode[] {
  const node = findNode(nodes, id);
  if (!node) return nodes;
  return insertNodes(removeNodes(nodes, [id]), parentId, [{ ...node, ...patch }], index);
}

/** Puts `replacement` where `id` was. */
export function replaceNode(nodes: DesignNode[], id: string, replacement: DesignNode): DesignNode[] {
  const parent = parentOf(nodes, id);
  const index = (parent ? parent.children! : nodes).findIndex((n) => n.id === id);
  return insertNodes(removeNodes(nodes, [id]), parent?.id ?? null, [replacement], index);
}

/**
 * Copies a node with new ids. Breakpoints and variants get new ids too, and their overrides and the
 * main's props follow the renamed layers, so a copy is as valid as the original.
 */
export function cloneNode(node: DesignNode): DesignNode {
  const ids = new Map<string, string>();
  const rename = (n: DesignNode): DesignNode => {
    const id = newId(n.type);
    ids.set(n.id, id);
    return { ...n, id, children: n.children?.map(rename) };
  };
  const copy = rename(node);
  // Keys look like "<layer>" or "<instance>::<layer>"; only the first part names a copied layer.
  const key = (k: string) => {
    const [first, ...rest] = k.split('::');
    return [ids.get(first) ?? first, ...rest].join('::');
  };
  const rekey = <T>(map?: Record<string, T>) => map && Object.fromEntries(Object.entries(map).map(([k, v]) => [key(k), v]));
  const contexts = new Map<string, string>();
  const fix = (n: DesignNode): DesignNode => {
    const next = { ...n, children: n.children?.map(fix) };
    if (n.breakpoints) next.breakpoints = n.breakpoints.map((b) => ({ ...b, id: newId('bp'), overrides: rekey(b.overrides) }));
    if (n.variants) {
      next.variants = n.variants.map((v) => {
        const id = newId('variant');
        contexts.set(v.id, id);
        return { ...v, id, overrides: rekey(v.overrides) };
      });
      if (typeof n.hoverVariant === 'string') next.hoverVariant = contexts.get(n.hoverVariant);
      const ref = <T>(r: T) => (typeof r === 'string' ? (contexts.get(r) ?? r) : r);
      if (n.interactions)
        next.interactions = n.interactions.map((ix) => ({
          ...ix,
          ...(ix.from !== undefined && { from: ref(ix.from) }),
          ...(ix.to !== undefined && { to: ref(ix.to) }),
        }));
    }
    if (n.props) next.props = n.props.map((p) => (p.layer === undefined ? p : { ...p, layer: key(p.layer) }));
    return next;
  };
  return fix(copy);
}
