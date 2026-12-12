import type { DesignDoc, DesignNode, Hover, MotionValues, OverlayOptions } from './doc';
import { stackCss } from './layout';
import { APPEAR_TRIGGERS, appearFrom, appearTiming, cleanValues, LEGACY_HOVER, PAGE_TRANSITIONS, timing, timingData, transitionDecl } from './motion';
import type { Timing } from './motion';
import { breakpointView, expand } from './resolve';
import { RUNTIME } from './runtime';
import { isMedia, lottieAspect, mediaOptions, mediaSrc } from './media';
import { variableCss } from './tokens';

export type Css = Record<string, string | number>;

/** Layout-aware CSS for a node; shared by the canvas, preview, and export so they always agree. */
export function nodeCss(node: DesignNode, parent?: DesignNode, site = false): Css {
  const css: Css = { ...node.style, boxSizing: 'border-box' };
  const pos = node.position;
  // Absolute and fixed layers leave the stack they are in.
  const inFlow = Boolean(parent?.layout) && pos !== 'absolute' && pos !== 'fixed';
  const row = parent?.layout?.direction === 'row';
  const grid = parent?.layout?.direction === 'grid';
  const width = node.widthMode ?? 'fixed';
  const height = node.heightMode ?? 'fixed';
  const pin = node.pin && typeof node.pin === 'object' ? node.pin : {};
  const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

  // The canvas is one transformed layer, where fixed would act like absolute anyway; only the site pins to the window.
  css.position = pos === 'fixed' ? (site ? 'fixed' : 'absolute') : (pos ?? (inFlow ? 'relative' : 'absolute'));
  if (!inFlow) {
    if (finite(pin.right) && !finite(pin.left)) css.right = pin.right;
    else css.left = finite(pin.left) ? pin.left : node.x;
    if (finite(pin.bottom) && !finite(pin.top)) css.bottom = pin.bottom;
    else css.top = finite(pin.top) ? pin.top : node.y;
  } else if (pos === 'sticky') {
    for (const side of ['top', 'right', 'bottom', 'left'] as const) if (finite(pin[side])) css[side] = pin[side];
    if (!Object.values(pin).some(finite)) css.top = 0;
  }
  if ((pos === 'sticky' || pos === 'fixed') && css.zIndex === undefined) css.zIndex = 10;
  css.width = width === 'hug' ? 'max-content' : node.width;
  css.height = height === 'hug' ? 'auto' : node.height;
  if (inFlow) {
    css.flexShrink = 0;
    if (width === 'fill') {
      // A grid child fills its column.
      if (grid) Object.assign(css, { width: '100%', minWidth: 0 });
      else if (row) Object.assign(css, { flex: '1 1 0', width: 'auto', minWidth: 0 });
      else Object.assign(css, { alignSelf: 'stretch', width: 'auto' });
    }
    if (height === 'fill') {
      if (row) Object.assign(css, { alignSelf: 'stretch', height: 'auto' });
      else Object.assign(css, { flex: '1 1 0', height: 'auto', minHeight: 0 });
    }
  }
  if (node.layout) {
    // Gap and padding bound to a design value in `style` win over the stack's numbers.
    stackCss(css, node);
  }
  if (node.type === 'ellipse') css.borderRadius = '50%';
  if (node.type === 'text') css.whiteSpace = width === 'hug' ? 'pre' : 'pre-wrap';
  if (node.type === 'image' || isMedia(node.type)) css.overflow = 'hidden';
  if (node.hidden) css.display = 'none';
  return css;
}

/** A page frame becomes the document body's content: it fills the window instead of sitting on a canvas. */
function pageCss(page: DesignNode): Css {
  const css = nodeCss(page);
  delete css.left;
  delete css.top;
  css.position = 'relative';
  css.minHeight = page.heightMode === 'hug' ? 0 : page.height;
  css.height = 'auto';
  if (page.layout) css.width = '100%';
  else css.margin = '0 auto';
  return css;
}

const UNITLESS = new Set(['opacity', 'fontWeight', 'lineHeight', 'zIndex', 'flex', 'flexGrow', 'flexShrink', 'order']);

const escapeHtml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');

const kebab = (key: string) => key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
const cssValue = (key: string, value: string | number) =>
  String(typeof value === 'number' && !UNITLESS.has(key) ? `${value}px` : value).replace(/[;{}<>]/g, '');

function declarations(css: Css): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(css)) {
    if (/^[a-zA-Z]+$/.test(key)) out[kebab(key)] = cssValue(key, value);
  }
  return out;
}

const block = (decls: Record<string, string>) =>
  Object.entries(decls)
    .map(([k, v]) => `${k}:${v}`)
    .join(';');

/**
 * Declarations that turn `base` into `alt`; properties `alt` lacks go back to the browser default. The reverts come
 * first, so reverting a shorthand (`padding`) never undoes the longhands (`padding-top`) that replace it.
 */
function delta(base: Record<string, string>, alt: Record<string, string>): string {
  const out: string[] = [];
  for (const k of Object.keys(base)) if (!(k in alt)) out.push(`${k}:revert`);
  for (const [k, v] of Object.entries(alt)) if (base[k] !== v) out.push(`${k}:${v}`);
  return out.join(';');
}

const safeUrl = (url: string | undefined, pattern: RegExp) => (url && pattern.test(url.trim()) ? url.trim() : undefined);
const num = (value: unknown, fallback: number) => (typeof value === 'number' && Number.isFinite(value) ? value : fallback);
/** Colors and shadows: no characters that could end a declaration or a rule. */
const safeCss = (value: unknown) => (typeof value === 'string' && /^[#\w\s(),.%-]+$/.test(value) ? value : undefined);
/** JSON for a data attribute; only numbers and strings this file generated go in. */
const dataAttr = (name: string, value: unknown) => `data-${name}="${escapeHtml(JSON.stringify(value))}"`;

/** Hover and press: one rule each, plus the transitions they need. */
function effectDecls(h: Hover): string[] {
  const out: string[] = [];
  const x = num(h.x, 0);
  const y = num(h.y, 0);
  const scale = num(h.scale, 1);
  const rotate = num(h.rotate, 0);
  if (x || y || rotate || scale !== 1) {
    const parts = [x || y ? (x ? `translate(${x}px,${y}px)` : `translateY(${y}px)`) : '', rotate ? `rotate(${rotate}deg)` : '', `scale(${scale})`];
    out.push(`transform:${parts.filter(Boolean).join(' ')}!important`);
  }
  if (h.opacity !== undefined) out.push(`opacity:${num(h.opacity, 1)}!important`);
  const bg = safeCss(h.background);
  if (bg) out.push(`background:${bg}!important`);
  const shadow = safeCss(h.boxShadow);
  if (shadow) out.push(`box-shadow:${shadow}!important`);
  return out;
}

const EFFECT_PROPS = ['transform', 'opacity', 'background', 'box-shadow'];
const effectTiming = (h: Hover) => (h.transition ? timing(h.transition) : LEGACY_HOVER);

/**
 * Rules for a layer's hover and press effects and its transition. `scoped` is the timing of the variant changes the
 * layer takes part in; the effects' own timings follow it, so the last one listed wins for their properties.
 */
function effectRules(cls: string, node: DesignNode, scoped?: Timing): string[] {
  const rules: string[] = [];
  const items: [string, Timing][] = scoped ? [['all', scoped]] : [];
  const hover = node.hover && effectDecls(node.hover);
  const press = node.press && effectDecls(node.press);
  if (hover?.length) items.push(...EFFECT_PROPS.map((p): [string, Timing] => [p, effectTiming(node.hover!)]));
  else if (press?.length) items.push(...EFFECT_PROPS.map((p): [string, Timing] => [p, effectTiming(node.press!)]));
  if (items.length) rules.push(`.${cls}{${transitionDecl(items)}}`);
  if (hover?.length) rules.push(`.${cls}:hover{${hover.join(';')}}`);
  if (press?.length) {
    const t = transitionDecl(EFFECT_PROPS.map((p): [string, Timing] => [p, effectTiming(node.press!)]));
    rules.push(`.${cls}:active{${press.join(';')};${t}}`);
  }
  return rules;
}

/** Top-level frames that are site pages; main components and overlays live on the canvas but are not pages. */
export const sitePages = (nodes: DesignNode[]) => nodes.filter((n) => n.type === 'frame' && !n.hidden && !n.component && !n.overlay);
export const overlayFrames = (nodes: DesignNode[]) => nodes.filter((n) => n.type === 'frame' && !n.component && Boolean(n.overlay));

interface MediaView {
  media: string;
  node: DesignNode;
  parent?: DesignNode;
}

/**
 * How a layer looks while the instance it belongs to is hovered (`scope` is `.nX:hover`) or shows another variant
 * (`.nX[data-v="2"]`), with the timing of that change.
 */
interface ScopedView {
  scope: string;
  node: DesignNode;
  parent?: DesignNode;
  timing: Timing;
}

/** The fixed transition hover variants had before transitions could be set. */
const LEGACY_ALL: Timing = { ...LEGACY_HOVER };

/** An overlay frame sits in the middle of its backdrop instead of at its canvas position. */
function overlayCss(node: DesignNode): Css {
  const css = nodeCss(node, undefined, true);
  delete css.left;
  delete css.top;
  css.position = 'relative';
  css.maxWidth = '100%';
  return css;
}

const motionData = (v: MotionValues | undefined) => cleanValues(v);

/** Builds one self-contained HTML file in which each page frame is a page and breakpoints become media queries. */
export function exportHtml(doc: DesignDoc, startId?: string): string {
  const all = expand(doc.nodes);
  const pages = sitePages(all);
  const baseRules: string[] = [];
  const mediaRules = new Map<string, string[]>();
  // Embedded files (images, videos, animations) are written once and shared, so one reused by many instances does not repeat.
  const assetIndex = new Map<string, number>();
  const asset = (src: string) => {
    let index = assetIndex.get(src);
    if (index === undefined) assetIndex.set(src, (index = assetIndex.size));
    return index;
  };
  let counter = 0;

  const renderNode = (
    node: DesignNode,
    parent: DesignNode | undefined,
    variants: MediaView[],
    scoped: ScopedView[],
    insideLink: boolean,
    kind: 'page' | 'overlay' | 'layer',
  ): string => {
    const cls = `n${counter++}`;
    const isPage = kind === 'page';
    const cssOf = (n: DesignNode, p?: DesignNode) => (isPage ? pageCss(n) : kind === 'overlay' ? overlayCss(n) : nodeCss(n, p, true));
    const base = declarations(cssOf(node, parent));
    if (node.ticker) base.overflow = 'hidden';
    baseRules.push(`.${cls}{${block(base)}}`);
    for (const v of variants) {
      const changes = delta(base, declarations(cssOf(v.node, v.parent)));
      if (changes) mediaRules.set(v.media, [...(mediaRules.get(v.media) ?? []), `.${cls}{${changes}}`]);
    }
    // A hover variant or an interaction restyles the instance and its layers; each gets the differences under the instance's scope.
    const mine: ScopedView[] = [];
    const own = node.transition ? timing(node.transition) : undefined;
    if (node.hoverState) mine.push({ scope: `.${cls}:hover`, node: node.hoverState, parent, timing: own ?? LEGACY_ALL });
    node.machine?.views.forEach((v, k) => {
      if (k) mine.push({ scope: `.${cls}[data-v="${k}"]`, node: v, parent, timing: own ?? timing(undefined) });
    });
    const states = [...scoped, ...mine];
    const selector = (h: ScopedView) => (mine.includes(h) ? h.scope : `${h.scope} .${cls}`);
    for (const h of states) {
      const changes = delta(base, declarations(nodeCss(h.node, h.parent, true)));
      if (changes) baseRules.push(`${selector(h)}{${changes}}`);
    }
    baseRules.push(...effectRules(cls, node, states.at(-1)?.timing));

    const attrs = [`class="${cls}${isPage ? ' page' : ''}"`];
    if (isPage) attrs.unshift(`id="${escapeHtml(node.id)}"`);
    else if (node.scrollSection) attrs.unshift(`id="${escapeHtml(node.scrollSection)}"`);
    if (!isPage) attrs.push(`data-id="${escapeHtml(node.id)}"`);
    if (isPage) {
      const pt = node.pageTransition ?? doc.pageTransition;
      if (pt && pt.type !== 'none' && (PAGE_TRANSITIONS as readonly string[]).includes(pt.type)) {
        attrs.push(dataAttr('pt', { type: pt.type, t: timingData(timing(pt.transition, { type: 'ease', ease: 'easeInOut', duration: 400 })) }));
      }
    }
    if (node.appear) {
      const a = node.appear;
      const trigger = a.trigger === 'scroll' ? 'inView' : (APPEAR_TRIGGERS as readonly string[]).includes(a.trigger) ? a.trigger : 'load';
      attrs.push(
        dataAttr('appear', {
          tr: trigger,
          from: appearFrom(a),
          ...(a.exit && { exit: motionData(a.exit) }),
          th: Math.min(1, Math.max(0, num(a.threshold, 0.15))),
          off: num(a.offset, 0),
          rp: a.replay === true,
          t: timingData(appearTiming(a)),
        }),
      );
    }
    if (node.loop?.to) {
      attrs.push(
        dataAttr('loop', {
          to: motionData(node.loop.to),
          mirror: node.loop.type === 'mirror',
          t: timingData(timing(node.loop.transition, { type: 'ease', ease: 'easeInOut', duration: 1000 })),
        }),
      );
    }
    if (node.scrollTransform) {
      const s = node.scrollTransform;
      const page = s.trigger === 'page';
      attrs.push(
        dataAttr('st', { tr: page ? 'page' : 'layer', s: num(s.start, 0), e: num(s.end, page ? 500 : 1), from: motionData(s.from), to: motionData(s.to) }),
      );
    }
    if (node.scrollSpeed !== undefined) attrs.push(`data-ss="${num(node.scrollSpeed, 1)}"`);
    if (node.ticker) {
      const t = node.ticker;
      const dir = ['left', 'right', 'up', 'down'].includes(t.direction ?? '') ? t.direction : 'left';
      attrs.push(
        dataAttr('ticker', {
          speed: Math.max(1, num(t.speed, 50)),
          dir,
          ...(t.gap !== undefined && { gap: num(t.gap, 0) }),
          ...(t.hoverSpeed !== undefined && { hover: Math.max(0, num(t.hoverSpeed, 0)) }),
        }),
      );
    }
    if (node.textEffect && node.type === 'text') {
      const t = node.textEffect;
      attrs.push(
        dataAttr('te', {
          split: ['char', 'word', 'line'].includes(t.split ?? '') ? t.split : 'word',
          st: Math.max(0, num(t.stagger, 40)),
          tr: t.trigger === 'inView' ? 'inView' : 'load',
          rp: t.replay === true,
          from: t.initial ? motionData(t.initial) : { opacity: 0, y: 12 },
          t: timingData(timing(t.transition)),
        }),
      );
    }
    if (node.machine) {
      attrs.push(
        'data-v="0"',
        dataAttr(
          'ix',
          node.machine.moves.map(({ ix, go }) => ({
            on: ix.on,
            go,
            ...(ix.delay !== undefined && { d: Math.max(0, num(ix.delay, 0)) }),
            ...(ix.offset !== undefined && { off: num(ix.offset, 0) }),
            ...(ix.overlay && { ov: ix.overlay }),
            tg: ix.toggle !== false,
            rp: ix.replay === true,
            ...(ix.transition && { t: timingData(timing(ix.transition)) }),
          })),
        ),
        dataAttr('t', timingData(own ?? timing(undefined))),
      );
    }

    let tag = 'div';
    const link = node.link;
    if (!insideLink && link) {
      const url = safeUrl(link.url, /^(https?:|mailto:|tel:)/i);
      if (link.close) {
        tag = 'a';
        attrs.push('href="#"', 'data-close=""');
      } else if (link.overlay) {
        tag = 'a';
        attrs.push('href="#"', `data-open="${escapeHtml(link.overlay)}"`);
      } else if (link.frame || link.section) {
        tag = 'a';
        attrs.push(`href="#${escapeHtml(encodeURIComponent(link.frame ?? link.section!))}"`);
        if (link.frame) attrs.push(`data-goto="${escapeHtml(link.frame)}"`);
        if (link.section)
          attrs.push(`data-section="${escapeHtml(link.section)}"`, `data-smooth="${link.smooth === false ? 0 : 1}"`, `data-offset="${num(link.offset, 0)}"`);
      } else if (url) {
        tag = 'a';
        attrs.push(`href="${escapeHtml(url)}"`);
        if (/^https?:/i.test(url) && link.newTab !== false) attrs.push('target="_blank"', 'rel="noopener"');
      }
    }

    let content = (node.children ?? [])
      .map((child, i) =>
        renderNode(
          child,
          node,
          variants.map((v) => ({ media: v.media, node: v.node.children![i], parent: v.node })),
          // A variant may swap a nested instance, so its layers need not line up with these.
          states.flatMap((h): ScopedView[] =>
            h.node.children?.[i]?.id === child.id ? [{ scope: h.scope, node: h.node.children[i], parent: h.node, timing: h.timing }] : [],
          ),
          insideLink || tag === 'a',
          'layer',
        ),
      )
      .join('');
    if (node.type === 'text') {
      content = escapeHtml(node.text ?? '');
      // CSS cannot change text, so each variant's text is rendered too and shown in its scope.
      const alts = node.textEffect ? [] : states.filter((h) => (h.node.text ?? '') !== (node.text ?? ''));
      if (alts.length) {
        content = `<span class="t0">${content}</span>`;
        alts.forEach((h, i) => {
          const sel = selector(h);
          baseRules.push(`.${cls}>.t${i + 1}{display:none}${sel}>.t0{display:none}${sel}>.t${i + 1}{display:inline}`);
          content += `<span class="t${i + 1}">${escapeHtml(h.node.text ?? '')}</span>`;
        });
      }
    }
    if (node.type === 'image') {
      const src = safeUrl(node.src, /^(https?:|data:image\/)/i) ?? '';
      const style = 'display:block;width:100%;height:100%;object-fit:cover';
      const from = src.startsWith('data:') ? `data-asset="${asset(src)}"` : `src="${escapeHtml(src)}"`;
      content = `<img ${from} alt="${escapeHtml(node.name ?? '')}" style="${style}">`;
    }
    if (isMedia(node.type)) {
      const src = mediaSrc(node);
      const o = mediaOptions(node);
      const fill = 'display:block;width:100%;height:100%';
      const where = src && (src.startsWith('data:') ? { a: asset(src) } : { src });
      if (!where) content = '';
      else if (node.type === 'video') {
        const from = 'a' in where ? `data-asset="${where.a}"` : `src="${escapeHtml(where.src)}"`;
        const flags = [o.autoplay && 'autoplay', o.loop && 'loop', o.muted && 'muted', o.controls && 'controls', 'playsinline'].filter(Boolean).join(' ');
        const poster = o.poster ? ` poster="${escapeHtml(o.poster)}"` : '';
        const rate = o.speed !== 1 ? ` data-rate="${o.speed}"` : '';
        content = `<video ${from} ${flags}${poster}${rate} preload="auto" aria-label="${escapeHtml(node.name ?? '')}" style="${fill};object-fit:${o.fit}"></video>`;
      } else if (node.type === 'lottie') {
        content = `<div ${dataAttr('lottie', { ...where, auto: o.autoplay, loop: o.loop, speed: o.speed, par: lottieAspect(o.fit) })} role="img" aria-label="${escapeHtml(node.name ?? '')}" style="${fill}"></div>`;
      } else {
        const rive = {
          ...where,
          auto: o.autoplay,
          fit: o.fit,
          ...(o.artboard && { ab: o.artboard }),
          ...(o.stateMachine && { sm: o.stateMachine }),
          ...(o.animation && { an: o.animation }),
        };
        content = `<canvas ${dataAttr('rive', rive)} role="img" aria-label="${escapeHtml(node.name ?? '')}" style="${fill}"></canvas>`;
      }
    }
    return `<${tag} ${attrs.join(' ')}>${content}</${tag}>`;
  };

  const body = pages
    .map((page) => {
      // Each breakpoint covers from its own width up to just below the next larger layout.
      const sorted = [...(page.breakpoints ?? [])].sort((a, b) => b.width - a.width);
      const variants = sorted.map((bp, i) => {
        const upper = (i === 0 ? page.width : sorted[i - 1].width) - 1;
        const media = i === sorted.length - 1 ? `(max-width:${upper}px)` : `(min-width:${bp.width}px) and (max-width:${upper}px)`;
        return { media, node: breakpointView(page, bp) };
      });
      return renderNode(page, undefined, variants, [], false, 'page');
    })
    .join('\n');

  const overlayHtml = overlayFrames(all)
    .filter((o) => !o.hidden)
    .map((o) => {
      const opts: OverlayOptions = typeof o.overlay === 'object' ? o.overlay : {};
      const place = ['center', 'top', 'bottom', 'left', 'right'].includes(opts.placement ?? '') ? opts.placement : 'center';
      const backdrop = safeCss(opts.backdrop) ?? 'rgba(0,0,0,.5)';
      const frame = renderNode(o, undefined, [], [], false, 'overlay');
      return `<div class="ovl off ovl-${place}" id="${escapeHtml(o.id)}" data-overlay="" role="dialog" aria-modal="true" data-bgclose="${opts.closeOnBackdrop === false ? 0 : 1}" data-esc="${opts.closeOnEsc === false ? 0 : 1}"><div class="ovl-bg" style="background:${escapeHtml(backdrop)}"></div>${frame}</div>`;
    })
    .join('\n');

  const media = [...mediaRules].map(([query, rules]) => `@media ${query}{${rules.join('')}}`).join('');
  const start = startId && pages.some((p) => p.id === startId) ? startId : (pages[0]?.id ?? '');
  const reduced = ['user', 'ignore', 'always'].includes(doc.reducedMotion ?? '') ? doc.reducedMotion : 'user';
  return `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${escapeHtml(pages[0]?.name ?? 'Site')}</title>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&display=swap">
<style>${doc.tokens?.length ? `:root{${variableCss(doc)}}` : ''}*{box-sizing:border-box}body{margin:0;font-family:Inter,system-ui,sans-serif}a{color:inherit;text-decoration:none}.off{display:none!important}${SITE_CSS}${baseRules.join('')}${media}</style>
</head><body data-start="${escapeHtml(start)}" data-rm="${reduced}">
${body}
${overlayHtml}
${assetIndex.size ? `<script>(()=>{const A=window.__assets=${JSON.stringify([...assetIndex.keys()]).replace(/<\//g, '<\\/')};document.querySelectorAll('[data-asset]').forEach((e)=>{e.src=A[+e.dataset.asset]})})()</script>` : ''}
<script>${RUNTIME}</script></body></html>`;
}

const SITE_CSS = [
  '.ovl{position:fixed;inset:0;z-index:1000;display:flex;overflow:auto}',
  '.ovl-center{align-items:center;justify-content:center}.ovl-top{align-items:flex-start;justify-content:center}.ovl-bottom{align-items:flex-end;justify-content:center}',
  '.ovl-left{align-items:center;justify-content:flex-start}.ovl-right{align-items:center;justify-content:flex-end}',
  '.ovl-bg{position:absolute;inset:0}',
  // Page transitions are animated by the script; the browser's own cross-fade would run on top.
  '::view-transition-old(root),::view-transition-new(root){animation:none;mix-blend-mode:normal}',
  // Reduced motion: as in Framer, only opacity animates.
  '.rm *{transition-property:opacity!important}',
].join('');
