import { mediaErrors } from './media';
import { motionErrors, pageTransitionErrors } from './motion';
import type { APPEAR_PRESETS, APPEAR_TRIGGERS, INTERACTION_TRIGGERS, PAGE_TRANSITIONS } from './motion';
import { layoutIssues, layoutWarnings } from './layout';
import { missingTokenRefs, tokenIssues } from './tokens';
import type { Theme, Token } from './tokens';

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
  /** Set only on the resolved view of an instance; never stored. */
  instanceOf?: string;
  /** Set only on the resolved view of an instance: how it looks while hovered. */
  hoverState?: DesignNode;
  /** Set only on the resolved view of an instance with interactions. */
  machine?: StateMachine;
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
  /** Which token values show: `dark` uses each token's `dark` value when it has one. */
  theme?: Theme;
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

const TYPES: NodeType[] = ['frame', 'rectangle', 'ellipse', 'text', 'image', 'video', 'lottie', 'rive', 'instance'];
const isNumber = (v: unknown) => typeof v === 'number' && Number.isFinite(v);
const isObject = (v: unknown) => typeof v === 'object' && v !== null && !Array.isArray(v);

const isValues = (v: unknown): v is VariantValues => isObject(v) && Object.values(v as object).every((x) => typeof x === 'string');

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

export function validateDoc(value: unknown): string[] {
  if (!isObject(value)) return ['문서는 객체여야 합니다'];
  const doc = value as DesignDoc;
  const errors: string[] = tokenIssues(value as Record<string, unknown>).errors;
  if (doc.version !== 2) errors.push('version은 2여야 합니다');
  if (!Array.isArray(doc.nodes)) return [...errors, 'nodes는 배열이어야 합니다'];

  const seen = new Set<string>();
  const pageIds = new Set<string>();
  if (doc.pages !== undefined) {
    if (!Array.isArray(doc.pages)) errors.push('pages는 배열이어야 합니다');
    else
      doc.pages.forEach((p, i) => {
        if (!isObject(p) || typeof p.id !== 'string' || !p.id || typeof p.name !== 'string') errors.push(`pages[${i}]: id와 name이 필요합니다`);
        else if (pageIds.has(p.id)) errors.push(`pages[${i}]: id 중복 "${p.id}"`);
        else pageIds.add(p.id);
      });
  }
  // Breakpoint and variant ids name the editing context, so they share one namespace.
  const contextIds = new Set<string>();
  const mains = new Map<string, DesignNode>();
  const instances: { node: DesignNode; where: string }[] = [];
  const addContextId = (id: unknown, where: string) => {
    if (typeof id !== 'string' || !id || id.includes('::')) errors.push(`${where}: id가 필요합니다 ("::" 없이)`);
    else if (contextIds.has(id)) errors.push(`${where}: id 중복 "${id}"`);
    else contextIds.add(id);
  };
  /** Checks property values against the main's variant properties. */
  const checkValues = (main: DesignNode, values: unknown, where: string) => {
    if (values === undefined) return;
    if (!isValues(values)) return errors.push(`${where}: values는 문자열 값을 가진 객체여야 합니다`);
    const axes = (main.props ?? []).filter((p) => isObject(p) && p.type === 'variant');
    for (const [name, v] of Object.entries(values)) {
      const axis = axes.find((p) => p.name === name);
      if (!axis) errors.push(`${where}: "${name}"은 ${main.name ?? main.id}의 베리언트 속성이 아닙니다`);
      else if (Array.isArray(axis.values) && !axis.values.includes(v)) errors.push(`${where}: "${name}"에 "${v}" 값이 없습니다`);
    }
  };
  const visitComponent = (node: DesignNode, where: string) => {
    const layers = layersOf(node);
    if (node.props !== undefined) {
      if (!Array.isArray(node.props)) errors.push(`${where}: props는 배열이어야 합니다`);
      else
        node.props.forEach((p, i) => {
          const at = `${where}.props[${i}]`;
          if (!isObject(p) || typeof p.id !== 'string' || typeof p.name !== 'string') return errors.push(`${at}: id, name, type이 필요합니다`);
          if (!PROP_TYPES.includes(p.type)) return errors.push(`${at}: type은 ${PROP_TYPES.join(', ')} 중 하나여야 합니다`);
          if (node.props!.some((q, j) => j < i && q?.id === p.id)) errors.push(`${at}: id 중복 "${p.id}"`);
          if (node.props!.some((q, j) => j < i && q?.name === p.name)) errors.push(`${at}: 속성 이름 중복 "${p.name}"`);
          if (p.preferred !== undefined && (!Array.isArray(p.preferred) || p.preferred.some((c) => typeof c !== 'string')))
            errors.push(`${at}: preferred는 컴포넌트 id 배열이어야 합니다`);
          if (p.type === 'variant') {
            const values = p.values;
            if (!Array.isArray(values) || !values.length || values.some((v) => typeof v !== 'string' || !v))
              errors.push(`${at}: variant 속성에는 values(비어 있지 않은 문자열 배열)가 필요합니다`);
            else if (new Set(values).size !== values.length) errors.push(`${at}: values에 같은 값이 두 번 있습니다`);
            return;
          }
          if (typeof p.layer !== 'string') return errors.push(`${at}: ${p.type} 속성에는 layer가 필요합니다`);
          // Layers inside a nested instance ("<instance>::<layer>") are checked when that main is read.
          if (p.layer.includes('::')) return;
          const layer = layers.find((l) => l.id === p.layer);
          if (!layer) errors.push(`${at}: layer "${p.layer}"가 이 컴포넌트 안에 없습니다`);
          else if (p.type === 'text' && layer.type !== 'text') errors.push(`${at}: text 속성은 text 레이어에 연결해야 합니다`);
          else if (p.type === 'swap' && layer.type !== 'instance') errors.push(`${at}: swap 속성은 instance 레이어에 연결해야 합니다`);
          else if (p.type === 'slot' && layer.type !== 'frame') errors.push(`${at}: slot 속성은 frame 레이어에 연결해야 합니다`);
        });
    }
    checkValues(node, node.values, `${where}.values`);
    const hasAxes = Array.isArray(node.props) && node.props.some((p) => p?.type === 'variant');
    if (node.variants !== undefined) {
      if (!Array.isArray(node.variants)) errors.push(`${where}: variants는 배열이어야 합니다`);
      else {
        if (node.variants.length && !hasAxes) errors.push(`${where}: variants가 있으면 props에 variant 속성이 필요합니다`);
        node.variants.forEach((v, i) => {
          if (!isObject(v)) return errors.push(`${where}.variants[${i}]: id와 values가 필요합니다`);
          addContextId(v.id, `${where}.variants[${i}]`);
          if (hasAxes && !isValues(v.values)) errors.push(`${where}.variants[${i}]: values가 필요합니다`);
          else checkValues(node, v.values, `${where}.variants[${i}].values`);
          if (v.overrides !== undefined && !isObject(v.overrides)) errors.push(`${where}.variants[${i}]: overrides는 객체여야 합니다`);
        });
        if (hasAxes && !errors.length) {
          // Each variant is found by its values, so no two may share a combination.
          const seenCombos = new Map<string, string>();
          const axes = node.props!.filter((p) => p.type === 'variant');
          const combo = (values: VariantValues | undefined, fallback: VariantValues) =>
            axes.map((a) => `${a.name}=${values?.[a.name] ?? fallback[a.name]}`).join(', ');
          const own: VariantValues = Object.fromEntries(axes.map((a) => [a.name, node.values?.[a.name] ?? a.values![0]]));
          seenCombos.set(combo(own, own), node.id);
          node.variants.forEach((v, i) => {
            const key = combo(v.values, own);
            if (seenCombos.has(key)) errors.push(`${where}.variants[${i}]: "${key}" 조합이 ${seenCombos.get(key)}와 같습니다`);
            else seenCombos.set(key, v.id);
          });
        }
      }
    }
  };
  const visit = (node: DesignNode, where: string, topLevel: boolean) => {
    if (!isObject(node)) {
      errors.push(`${where}: 노드는 객체여야 합니다`);
      return;
    }
    if (typeof node.id !== 'string' || !node.id) errors.push(`${where}: id가 필요합니다`);
    else if (node.id.includes('::')) errors.push(`${where}: id에 "::"를 쓸 수 없습니다`);
    else if (seen.has(node.id)) errors.push(`${where}: id 중복 "${node.id}"`);
    else seen.add(node.id);
    if (!TYPES.includes(node.type)) errors.push(`${where}: type은 ${TYPES.join(', ')} 중 하나여야 합니다`);
    for (const key of ['x', 'y', 'width', 'height'] as const) {
      if (!isNumber(node[key])) errors.push(`${where}: ${key}는 숫자여야 합니다`);
    }
    errors.push(...layoutIssues(node, where).errors);
    if (node.type === 'instance' && typeof node.componentId !== 'string') errors.push(`${where}: instance에는 componentId가 필요합니다`);
    if (node.overrides !== undefined && !isObject(node.overrides)) errors.push(`${where}: overrides는 객체여야 합니다`);
    if (node.slot !== undefined && typeof node.slot !== 'string') errors.push(`${where}: slot은 문자열이어야 합니다`);
    if (node.description !== undefined && typeof node.description !== 'string') errors.push(`${where}: description은 문자열이어야 합니다`);
    errors.push(...motionErrors(node, where, topLevel));
    errors.push(...mediaErrors(node, where));
    if (node.type === 'instance') instances.push({ node, where });
    else if (node.expose !== undefined) errors.push(`${where}: expose는 instance에만 쓸 수 있습니다`);
    if (node.component) {
      mains.set(node.id, node);
      visitComponent(node, where);
    } else if (node.variants !== undefined || node.props !== undefined) {
      errors.push(`${where}: variants와 props는 메인 컴포넌트("component": true)에만 쓸 수 있습니다`);
    }
    if (node.page !== undefined) {
      if (!topLevel) errors.push(`${where}: page는 최상위 레이어에만 쓸 수 있습니다`);
      else if (typeof node.page !== 'string' || !pageIds.has(node.page)) errors.push(`${where}: page "${String(node.page)}"가 pages에 없습니다`);
    }
    if (node.breakpoints !== undefined) {
      if (!topLevel || node.type !== 'frame' || !Array.isArray(node.breakpoints)) errors.push(`${where}: breakpoints는 최상위 frame의 배열로만 쓸 수 있습니다`);
      else
        node.breakpoints.forEach((bp, i) => {
          if (!isObject(bp) || typeof bp.name !== 'string' || !isNumber(bp.width)) errors.push(`${where}.breakpoints[${i}]: id, name, width가 필요합니다`);
          else addContextId(bp.id, `${where}.breakpoints[${i}]`);
          if (bp.overrides !== undefined && !isObject(bp.overrides)) errors.push(`${where}.breakpoints[${i}]: overrides는 객체여야 합니다`);
        });
    }
    if (node.children !== undefined) {
      // An instance's children are its slot content.
      if ((node.type !== 'frame' && node.type !== 'instance') || !Array.isArray(node.children))
        errors.push(`${where}: children은 frame 또는 instance(슬롯 내용)의 배열로만 쓸 수 있습니다`);
      else node.children.forEach((c, i) => visit(c, `${where}.children[${i}]`, false));
    }
  };
  doc.nodes.forEach((n, i) => visit(n, `nodes[${i}]`, true));
  if (doc.reducedMotion !== undefined && !['user', 'ignore', 'always'].includes(doc.reducedMotion))
    errors.push('reducedMotion은 user, ignore, always 중 하나여야 합니다');
  errors.push(...pageTransitionErrors(doc.pageTransition, 'pageTransition'));

  const checkVariant = (owner: DesignNode, key: 'variant' | 'hoverVariant', main: DesignNode | undefined, where: string) => {
    const id = owner[key];
    if (id === undefined) return;
    if (key === 'hoverVariant' && isObject(id)) {
      if (main) checkValues(main, id, `${where}.hoverVariant`);
      return;
    }
    if (typeof id !== 'string') errors.push(`${where}: ${key}는 문자열이어야 합니다`);
    else if (main && !main.variants?.some((v) => v?.id === id)) errors.push(`${where}: ${key} "${id}"는 ${main.name ?? main.id}의 variants에 없습니다`);
  };
  /** Variant references of interactions: an id of one of the main's variants, or values of its variant properties. */
  const checkInteractions = (owner: DesignNode, main: DesignNode | undefined, where: string) => {
    if (!main || !Array.isArray(owner.interactions)) return;
    owner.interactions.forEach((ix, i) => {
      if (!isObject(ix)) return;
      for (const key of ['from', 'to'] as const) {
        const ref = ix[key];
        const at = `${where}.interactions[${i}].${key}`;
        if (ref === undefined) continue;
        if (typeof ref === 'string') {
          if (!main.variants?.some((v) => v?.id === ref)) errors.push(`${at}: "${ref}"는 ${main.name ?? main.id}의 variants에 없습니다`);
        } else checkValues(main, ref, at);
      }
    });
  };
  for (const main of mains.values()) {
    checkVariant(main, 'hoverVariant', main, `컴포넌트 ${main.id}`);
    checkInteractions(main, main, `컴포넌트 ${main.id}`);
  }
  for (const { node, where } of instances) {
    const main = mains.get(node.componentId ?? '');
    checkVariant(node, 'variant', main, where);
    checkVariant(node, 'hoverVariant', main, where);
    checkInteractions(node, main, where);
    if (node.variant !== undefined && node.values !== undefined) errors.push(`${where}: variant와 values는 함께 쓸 수 없습니다`);
    if (main) checkValues(main, node.values, `${where}.values`);
    else if (node.values !== undefined && !isValues(node.values)) errors.push(`${where}: values는 문자열 값을 가진 객체여야 합니다`);
    if (main && node.children?.length && !main.props?.some((p) => p?.type === 'slot'))
      errors.push(`${where}: children(슬롯 내용)은 slot 속성이 있는 컴포넌트의 인스턴스에만 쓸 수 있습니다`);
    for (const [key, o] of Object.entries(isObject(node.overrides) ? node.overrides! : {})) {
      if (!isObject(o)) errors.push(`${where}.overrides.${key}: 객체여야 합니다`);
      else if (o.componentId !== undefined && typeof o.componentId !== 'string') errors.push(`${where}.overrides.${key}: componentId는 문자열이어야 합니다`);
      else if (o.values !== undefined && !isValues(o.values)) errors.push(`${where}.overrides.${key}: values는 문자열 값을 가진 객체여야 합니다`);
    }
  }
  return errors;
}

/**
 * Version 1 files had one fixed page; it becomes a single top-level frame. Variants from before variant properties
 * become values of one "State" property, and a variant given only a name ("Size=Large, State=Hover", or a value of
 * the only variant property) gets the matching `values`.
 */
function migrate(raw: unknown): unknown {
  const old = raw as { version?: number; page?: { width: number; height: number; background: string }; nodes?: DesignNode[] } | null;
  if (old?.version === 1 && old.page && Array.isArray(old.nodes)) {
    const { width, height, background } = old.page;
    return {
      version: 2,
      nodes: [{ id: 'page-root', type: 'frame', name: 'Page', x: 0, y: 0, width, height, style: { background }, children: old.nodes }],
    };
  }
  if (!isObject(raw) || !Array.isArray((raw as DesignDoc).nodes)) return raw;
  const fix = (node: DesignNode): DesignNode => {
    if (!isObject(node)) return node;
    let next = Array.isArray(node.children) ? { ...node, children: node.children.map(fix) } : node;
    if (next.component && Array.isArray(next.variants) && next.variants.some((v) => isObject(v) && v.values === undefined && typeof v.name === 'string'))
      next = migrateVariants(next);
    return next;
  };
  return { ...(raw as DesignDoc), nodes: (raw as DesignDoc).nodes.map(fix) };
}

function migrateVariants(main: DesignNode): DesignNode {
  const props = Array.isArray(main.props) ? main.props.map((p) => (isObject(p) ? { ...p } : p)) : [];
  let axes = props.filter((p) => isObject(p) && p.type === 'variant');
  if (!axes.length) {
    const name = props.some((p) => p?.name === 'State') ? 'Variant' : 'State';
    const id = props.some((p) => p?.id === `${main.id}-state`) ? `${main.id}-state-${props.length}` : `${main.id}-state`;
    const axis: ComponentProp = { id, name, type: 'variant', values: ['Default'] };
    props.unshift(axis);
    axes = [axis];
  }
  const add = (axis: ComponentProp, value: string) => {
    if (!Array.isArray(axis.values)) axis.values = [];
    if (!axis.values.includes(value)) axis.values = [...axis.values, value];
  };
  const variants = main.variants!.map((v) => {
    if (!isObject(v) || v.values !== undefined || typeof v.name !== 'string') return v;
    const { name, ...rest } = v;
    const values: VariantValues = {};
    if (name.includes('=')) {
      for (const part of name.split(',')) {
        const [key, val] = part.split('=').map((t) => t.trim());
        const axis = axes.find((a) => a.name === key);
        if (axis && val) {
          add(axis, val);
          values[key] = val;
        }
      }
    } else if (axes.length === 1) {
      add(axes[0], name);
      values[axes[0].name] = name;
    }
    return { ...rest, values };
  });
  return { ...main, props, variants };
}

/** Problems that do not stop the file from loading, such as a number token written as a string. `validate` lists them. */
export function docWarnings(doc: DesignDoc): string[] {
  return [...tokenIssues(doc as unknown as Record<string, unknown>).warnings, ...layoutWarnings(doc.nodes), ...missingTokenRefs(doc)];
}

export function parseDoc(text: string): { doc?: DesignDoc; errors: string[] } {
  try {
    const doc = migrate(JSON.parse(text)) as DesignDoc;
    const errors = validateDoc(doc);
    return errors.length ? { errors } : { doc, errors };
  } catch (e) {
    return { errors: [`JSON 파싱 실패: ${(e as Error).message}`] };
  }
}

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
