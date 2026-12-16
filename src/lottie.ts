/**
 * Turns a frame on the canvas into a Lottie animation.
 *
 * Layout, colors, and text positions are measured from the canvas DOM, so the result matches what the editor draws
 * (stacks, hug sizes, instances, and wrapping included). Motion comes from the layers' `appear`, `loop`, and
 * `textEffect`, sampled frame by frame with the same curves the site uses (springs included) and then thinned out;
 * that part is the Rust core's (src-tauri/wasm/src/ops/lottie.rs).
 *
 * - frame → precomp (clips to its size), with its fill and border as a shape layer under its children
 * - rectangle / ellipse → shape layer (solid or linear-gradient fill, border as stroke, corner radius)
 * - text, image, video and Rive frames → image layers rendered at 2x, so they need no fonts or players
 */
import { rust } from './core';
import type { DesignNode } from './doc';
import { nodeElement } from './dom';

export interface LottieOptions {
  fps: number;
  /** Total length in ms; `autoDuration` picks one from the motion. */
  duration?: number;
}
export interface LottieResult {
  json: LottieJson;
  warnings: string[];
  /** The length the motion needs, in ms. */
  autoDuration: number;
}
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type LottieJson = Record<string, any>;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Json = Record<string, any>;

const RASTER = 2;
const MAX_MS = 60_000;

// ---------- motion (the Rust core: src-tauri/wasm/src/ops/lottie.rs) ----------

/** What the motion rules read of a layer. */
type MotionPart = Pick<DesignNode, 'id' | 'name' | 'type' | 'appear' | 'textEffect' | 'loop' | 'ticker' | 'interactions'> & {
  machine?: boolean;
  hoverState?: boolean;
  hidden?: boolean;
  children?: MotionPart[];
};

function motionPart(n: DesignNode, deep = false): MotionPart {
  return {
    id: n.id,
    name: n.name,
    type: n.type,
    appear: n.appear,
    textEffect: n.textEffect,
    loop: n.loop,
    ticker: n.ticker,
    interactions: n.interactions,
    machine: n.machine ? true : undefined,
    hoverState: n.hoverState ? true : undefined,
    hidden: n.hidden,
    children: deep ? n.children?.map((c) => motionPart(c, true)) : undefined,
  };
}

/** A layer that does not move. */
const STILL: MotionPart = { id: '', type: 'frame' };

const r3 = (v: number) => Math.round(v * 1000) / 1000;

// ---------- colors and fills ----------

let probe: CanvasRenderingContext2D | null = null;
/** Any CSS color as [r, g, b, a] from 0 to 1, or null when it is not one. */
function parseColor(css: string): [number, number, number, number] | null {
  probe ??= document.createElement('canvas').getContext('2d');
  if (!probe) return null;
  probe.fillStyle = '#010203';
  probe.fillStyle = css;
  const v = String(probe.fillStyle);
  if (v === '#010203' && !/^#010203$/i.test(css.trim()) && !/rgb\(\s*1\D+2\D+3\s*\)/.test(css)) return null;
  const hex = v.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
  if (hex) return [parseInt(hex[1], 16) / 255, parseInt(hex[2], 16) / 255, parseInt(hex[3], 16) / 255, 1];
  const m = v.match(/rgba?\(([^)]+)\)/);
  if (!m) return null;
  const p = m[1]
    .split(/[\s,/]+/)
    .filter(Boolean)
    .map(Number);
  return [p[0] / 255, p[1] / 255, p[2] / 255, p[3] ?? 1];
}

/** Splits on commas that are not inside parentheses. */
function splitTop(s: string): string[] {
  const out: string[] = [];
  let depth = 0,
    start = 0;
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '(') depth++;
    else if (s[i] === ')') depth--;
    else if (s[i] === ',' && depth === 0) {
      out.push(s.slice(start, i).trim());
      start = i + 1;
    }
  }
  out.push(s.slice(start).trim());
  return out;
}

const SIDES: Record<string, number> = {
  top: 0,
  right: 90,
  bottom: 180,
  left: 270,
  'top right': 45,
  'right top': 45,
  'bottom right': 135,
  'right bottom': 135,
  'bottom left': 225,
  'left bottom': 225,
  'top left': 315,
  'left top': 315,
};

/** A linear-gradient as a Lottie gradient fill in a w×h box, or null. */
function gradientFill(css: string, w: number, h: number): Json | null {
  const m = css.match(/^linear-gradient\((.*)\)$/s);
  if (!m) return null;
  const parts = splitTop(m[1]);
  let angle = 180;
  const dir = parts[0].match(/^(-?[\d.]+)(deg|turn|rad)$/) ?? null;
  if (dir) {
    angle = Number(dir[1]) * (dir[2] === 'turn' ? 360 : dir[2] === 'rad' ? 180 / Math.PI : 1);
    parts.shift();
  } else if (parts[0].startsWith('to ')) {
    angle = SIDES[parts[0].slice(3).trim()] ?? 180;
    parts.shift();
  }
  const stops = parts.map((p) => {
    const pos = p.match(/\s(-?[\d.]+)%$/);
    const color = parseColor(pos ? p.slice(0, pos.index).trim() : p);
    return color && { color, pos: pos ? Number(pos[1]) / 100 : undefined };
  });
  if (stops.length < 2 || stops.some((s) => !s)) return null;
  const list = stops as { color: [number, number, number, number]; pos?: number }[];
  list.forEach((s, i) => {
    s.pos ??= i / (list.length - 1);
  });
  const rad = (angle * Math.PI) / 180;
  const len = Math.abs(w * Math.sin(rad)) + Math.abs(h * Math.cos(rad));
  const dx = (Math.sin(rad) * len) / 2,
    dy = (-Math.cos(rad) * len) / 2;
  const colors = list.flatMap((s) => [r3(s.pos!), ...s.color.slice(0, 3).map(r3)]);
  const alpha = list.some((s) => s.color[3] < 1) ? list.flatMap((s) => [r3(s.pos!), r3(s.color[3])]) : [];
  return {
    ty: 'gf',
    nm: 'Fill',
    o: { a: 0, k: 100 },
    r: 1,
    t: 1,
    s: { a: 0, k: [r3(w / 2 - dx), r3(h / 2 - dy)] },
    e: { a: 0, k: [r3(w / 2 + dx), r3(h / 2 + dy)] },
    g: { p: list.length, k: { a: 0, k: [...colors, ...alpha] } },
  };
}

// ---------- rasterizing ----------

function newCanvas(w: number, h: number) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.ceil(w * RASTER));
  c.height = Math.max(1, Math.ceil(h * RASTER));
  const ctx = c.getContext('2d')!;
  ctx.scale(RASTER, RASTER);
  return { c, ctx };
}

/** Draws the text of `el` where the browser laid it out, glyph run by glyph run. */
function rasterText(el: HTMLElement, w: number, h: number): string | null {
  const textNodes: Text[] = [];
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const t = walker.currentNode as Text;
    // Variant copies of the text are hidden spans; only the visible one is drawn.
    if (t.parentElement && t.parentElement.offsetParent === null && t.parentElement !== el) continue;
    if (t.data.length) textNodes.push(t);
  }
  if (!textNodes.length) return null;
  const box = el.getBoundingClientRect();
  const zoom = box.width / (el.offsetWidth || 1) || 1;
  const { c, ctx } = newCanvas(w, h);
  const range = document.createRange();
  for (const t of textNodes) {
    const cs = getComputedStyle(t.parentElement!);
    ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    ctx.fillStyle = cs.color;
    ctx.textBaseline = 'alphabetic';
    const ascent = ctx.measureText('Hg').fontBoundingBoxAscent;
    const spaced = cs.letterSpacing !== 'normal' && parseFloat(cs.letterSpacing) !== 0;
    let run = '',
      runX = 0,
      runTop = NaN;
    const flush = () => {
      if (run.trim()) ctx.fillText(run, runX, runTop + ascent);
      run = '';
    };
    let offset = 0;
    for (const ch of Array.from(t.data)) {
      range.setStart(t, offset);
      range.setEnd(t, offset + ch.length);
      offset += ch.length;
      if (ch === '\n') {
        flush();
        continue;
      }
      const rects = range.getClientRects();
      const r = rects[rects.length - 1];
      if (!r) continue;
      const x = (r.left - box.left) / zoom;
      const top = (r.top - box.top) / zoom;
      if (spaced || Number.isNaN(runTop) || Math.abs(top - runTop) > 1) {
        flush();
        runX = x;
        runTop = top;
      }
      run += ch;
    }
    flush();
  }
  return c.toDataURL('image/png');
}

async function loadImage(src: string): Promise<CanvasImageSource> {
  if (src.startsWith('data:')) {
    const img = new Image();
    img.src = src;
    await img.decode();
    return img;
  }
  const res = await fetch(src, { mode: 'cors' });
  if (!res.ok) throw new Error(String(res.status));
  return createImageBitmap(await res.blob());
}

/** Draws `source` into a w×h box like `object-fit`, clipped to the corner radius. */
function rasterFit(source: CanvasImageSource, sw: number, sh: number, w: number, h: number, fit: string, radius: number): string {
  const { c, ctx } = newCanvas(w, h);
  if (radius > 0) {
    ctx.beginPath();
    ctx.roundRect(0, 0, w, h, radius);
    ctx.clip();
  }
  let dw = w,
    dh = h;
  if (fit !== 'fill' && sw && sh) {
    const s = fit === 'contain' ? Math.min(w / sw, h / sh) : Math.max(w / sw, h / sh);
    dw = sw * s;
    dh = sh * s;
  }
  ctx.drawImage(source, (w - dw) / 2, (h - dh) / 2, dw, dh);
  return c.toDataURL('image/png');
}

// ---------- building layers ----------

interface Ctx {
  fps: number;
  frames: number;
  assets: Json[];
  warn: (m: string) => void;
  nextAsset: () => string;
}

function radiusOf(cs: CSSStyleDeclaration, w: number, h: number, name: string, warn: (m: string) => void): number {
  const corners = [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius];
  const px = corners.map((v) => (v.endsWith('%') ? (parseFloat(v) / 100) * Math.min(w, h) : parseFloat(v) || 0));
  if (px.some((v) => Math.abs(v - px[0]) > 0.5)) warn(`${name}: 모서리마다 다른 둥글기는 첫 번째 값으로 맞춥니다`);
  return Math.min(px[0], Math.min(w, h) / 2);
}

/** The node's own fill and border as Lottie shapes, or [] when it has none. */
function paint(el: HTMLElement, node: DesignNode, w: number, h: number, ctx: Ctx): Json[] {
  const cs = getComputedStyle(el);
  const name = node.name ?? node.id;
  const items: Json[] = [];
  const ellipse = node.type === 'ellipse';
  const radius = ellipse ? 0 : radiusOf(cs, w, h, name, ctx.warn);
  const bw = parseFloat(cs.borderTopWidth) || 0;
  const hasBorder = bw > 0 && cs.borderTopStyle !== 'none' && cs.borderTopStyle !== 'hidden';
  // The border is inside the box (border-box), and a Lottie stroke is centered on its path.
  const path = (inset: number) =>
    ellipse
      ? { ty: 'el', nm: 'Path', d: 1, s: { a: 0, k: [r3(w - inset * 2), r3(h - inset * 2)] }, p: { a: 0, k: [r3(w / 2), r3(h / 2)] } }
      : {
          ty: 'rc',
          nm: 'Path',
          d: 1,
          s: { a: 0, k: [r3(w - inset * 2), r3(h - inset * 2)] },
          p: { a: 0, k: [r3(w / 2), r3(h / 2)] },
          r: { a: 0, k: r3(Math.max(0, radius - inset)) },
        };
  const tr = () => ({
    ty: 'tr',
    p: { a: 0, k: [0, 0] },
    a: { a: 0, k: [0, 0] },
    s: { a: 0, k: [100, 100] },
    r: { a: 0, k: 0 },
    o: { a: 0, k: 100 },
    sk: { a: 0, k: 0 },
    sa: { a: 0, k: 0 },
  });

  const image = cs.backgroundImage && cs.backgroundImage !== 'none' ? cs.backgroundImage : '';
  const color = parseColor(cs.backgroundColor);
  let fill: Json | null = null;
  if (image) {
    fill = gradientFill(image, w, h);
    if (!fill) ctx.warn(`${name}: 이 배경(${image.slice(0, 40)}…)은 지원하지 않아 빠집니다`);
  }
  if (!fill && color && color[3] > 0)
    fill = { ty: 'fl', nm: 'Fill', c: { a: 0, k: color.slice(0, 3).map(r3).concat(1) }, o: { a: 0, k: r3(color[3] * 100) }, r: 1 };
  if (fill) items.push({ ty: 'gr', nm: 'Fill', it: [path(0), fill, tr()] });
  if (hasBorder) {
    const bc = parseColor(cs.borderTopColor);
    if (bc)
      items.push({
        ty: 'gr',
        nm: 'Border',
        it: [
          path(bw / 2),
          {
            ty: 'st',
            nm: 'Stroke',
            c: { a: 0, k: bc.slice(0, 3).map(r3).concat(1) },
            o: { a: 0, k: r3(bc[3] * 100) },
            w: { a: 0, k: bw },
            lc: 2,
            lj: 2,
            ml: 4,
          },
          tr(),
        ],
      });
  }
  // Lottie draws earlier items on top, so the border goes first.
  items.reverse();
  if (cs.boxShadow && cs.boxShadow !== 'none') ctx.warn(`${name}: 그림자는 Lottie에서 빠집니다`);
  if (cs.filter && cs.filter !== 'none') ctx.warn(`${name}: 필터(blur 등)는 Lottie에서 빠집니다`);
  return items;
}

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A layer's Lottie transform over the animation's frames. */
const transform = (box: Box, opacity: number, motion: MotionPart, ctx: Ctx): Json =>
  rust('lottie_transform', { node: motion, box, opacity, fps: ctx.fps, frames: ctx.frames });

function baseLayer(node: DesignNode, ty: number, box: Box, opacity: number, motion: MotionPart, ctx: Ctx, ind: number): Json {
  return { ddd: 0, ind, ty, nm: node.name ?? node.id, sr: 1, ks: transform(box, opacity, motion, ctx), ao: 0, ip: 0, op: ctx.frames + 1, st: 0, bm: 0 };
}

function imageAsset(ctx: Ctx, w: number, h: number, data: string): string {
  const id = ctx.nextAsset();
  ctx.assets.push({ id, w: r3(w), h: r3(h), u: '', p: data, e: 1 });
  return id;
}

/** The layers that draw `node` (its paint below its content), with `box` in its parent's space. */
/** Room around a precomp that does not clip, since precomps clip to their size and CSS frames show overflow. */
const SPILL = 1000;

async function layersFor(node: DesignNode, el: HTMLElement, box: Box, ctx: Ctx, ind: () => number, root = false): Promise<Json[]> {
  const name = node.name ?? node.id;
  const cs = getComputedStyle(el);
  const opacity = Number.isFinite(parseFloat(cs.opacity)) ? parseFloat(cs.opacity) : 1;
  const motion = motionPart(node);
  for (const w of rust<string[]>('lottie_motion_warnings', { node: motion })) ctx.warn(w);
  if (cs.transform && cs.transform !== 'none') ctx.warn(`${name}: 디자인에 넣은 transform 스타일은 빠집니다`);

  if (node.type === 'frame' || node.type === 'instance' || node.children?.length) {
    const children = (node.children ?? []).filter((c) => !c.hidden);
    const clips = root || ['hidden', 'clip'].includes(cs.overflowX) || ['hidden', 'clip'].includes(cs.overflowY);
    const m = clips ? 0 : SPILL;
    // The frame's own fill and border go under its children.
    const shapes = paint(el, node, box.w, box.h, ctx);
    const inner: Json[] = shapes.length
      ? [{ ...baseLayer({ ...node, name: `${name} 배경` }, 4, { x: m, y: m, w: box.w, h: box.h }, 1, STILL, ctx, ind()), shapes }]
      : [];
    for (const child of children) {
      const cel = el.querySelector<HTMLElement>(`:scope > [data-node-id="${CSS.escape(child.id)}"]`);
      if (!cel || cel.offsetParent === null) continue;
      // offsetLeft/Top start at the padding edge; the precomp starts at the border edge.
      inner.push(
        ...(await layersFor(
          child,
          cel,
          { x: cel.offsetLeft + el.clientLeft + m, y: cel.offsetTop + el.clientTop + m, w: cel.offsetWidth, h: cel.offsetHeight },
          ctx,
          ind,
        )),
      );
    }
    // Lottie draws the first layer on top; the design draws later children on top.
    const id = ctx.nextAsset();
    ctx.assets.push({ id, nm: name, layers: inner.reverse() });
    const layer = baseLayer(node, 0, { x: box.x - m, y: box.y - m, w: box.w + 2 * m, h: box.h + 2 * m }, opacity, motion, ctx, ind());
    return [{ ...layer, refId: id, w: r3(box.w + 2 * m), h: r3(box.h + 2 * m) }];
  }

  if (node.type === 'rectangle' || node.type === 'ellipse') {
    const shapes = paint(el, node, box.w, box.h, ctx);
    return shapes.length ? [{ ...baseLayer(node, 4, box, opacity, motion, ctx, ind()), shapes }] : [];
  }

  const shapes = paint(el, node, box.w, box.h, ctx);
  const under = shapes.length ? [{ ...baseLayer({ ...node, name: `${name} 배경` }, 4, box, opacity, motion, ctx, ind()), shapes }] : [];
  let data: string | null = null;
  try {
    if (node.type === 'text') {
      data = rasterText(el, box.w, box.h);
      if (cs.textShadow && cs.textShadow !== 'none') ctx.warn(`${name}: 글자 그림자는 빠집니다`);
    } else if (node.type === 'image') {
      const img = el.querySelector('img');
      const src = img?.currentSrc || img?.src || node.src;
      if (src) {
        const source = await loadImage(src);
        const sw = (source as HTMLImageElement).naturalWidth ?? (source as ImageBitmap).width;
        const sh = (source as HTMLImageElement).naturalHeight ?? (source as ImageBitmap).height;
        data = rasterFit(
          source,
          sw,
          sh,
          box.w,
          box.h,
          img ? getComputedStyle(img).objectFit : 'cover',
          radiusOf(cs, box.w, box.h, name, () => {}),
        );
        if (/^data:image\/(gif|apng|webp)/i.test(src) || /\.(gif|apng)(\?|$)/i.test(src)) ctx.warn(`${name}: 움직이는 이미지는 첫 프레임만 들어갑니다`);
      }
    } else if (node.type === 'video') {
      const v = el.querySelector('video');
      if (v && v.readyState >= 2)
        data = rasterFit(
          v,
          v.videoWidth,
          v.videoHeight,
          box.w,
          box.h,
          getComputedStyle(v).objectFit,
          radiusOf(cs, box.w, box.h, name, () => {}),
        );
      ctx.warn(`${name}: 비디오는 지금 보이는 한 장면으로 들어갑니다`);
    } else if (node.type === 'rive') {
      const c = el.querySelector('canvas');
      if (c) data = rasterFit(c, c.width, c.height, box.w, box.h, 'fill', 0);
      ctx.warn(`${name}: Rive는 지금 보이는 한 장면으로 들어갑니다`);
    } else if (node.type === 'lottie') {
      // The player draws SVG; the scene on screen now goes in as one picture.
      const svg = el.querySelector('svg');
      if (svg) {
        const copy = svg.cloneNode(true) as SVGSVGElement;
        copy.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
        copy.setAttribute('width', String(box.w));
        copy.setAttribute('height', String(box.h));
        copy.removeAttribute('style');
        const url = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(copy))}`;
        data = rasterFit(
          await loadImage(url),
          box.w,
          box.h,
          box.w,
          box.h,
          'fill',
          radiusOf(cs, box.w, box.h, name, () => {}),
        );
      }
      ctx.warn(`${name}: Lottie는 지금 보이는 한 장면으로 들어갑니다`);
    }
  } catch {
    ctx.warn(`${name}: 이미지를 읽지 못해 빠집니다 (다른 사이트 이미지가 CORS를 막았을 수 있습니다)`);
  }
  // Tainted canvases throw on toDataURL, caught above; nothing to draw leaves only the paint.
  const content = data ? [{ ...baseLayer(node, 2, box, opacity, motion, ctx, ind()), refId: imageAsset(ctx, box.w, box.h, data) }] : [];
  return [...under, ...content];
}

/** The length the motion of `node` and its layers needs, in ms. */
export const motionLength = (node: DesignNode): number => rust('lottie_motion_length', { node: motionPart(node, true) });

/** Converts the frame `node` (a resolved view node shown on the canvas) to Lottie JSON. */
export async function frameToLottie(node: DesignNode, options: LottieOptions, drawn?: HTMLElement): Promise<LottieResult> {
  // `drawn` is a copy of the frame drawn off the canvas (another version's frame, for its picture).
  const el = drawn ?? nodeElement(document, node.id, null);
  if (!el) throw new Error('캔버스에서 이 프레임을 찾지 못했습니다. 프레임이 있는 페이지를 열어 주세요.');
  const fps = Math.max(1, Math.min(120, Math.round(options.fps)));
  const autoDuration = motionLength(node);
  const duration = Math.max(100, Math.min(MAX_MS, options.duration ?? autoDuration));
  const frames = Math.max(1, Math.round((duration / 1000) * fps));
  const warnings = new Set<string>();
  let assetId = 0;
  let layerId = 0;
  const ctx: Ctx = { fps, frames, assets: [], warn: (m) => warnings.add(m), nextAsset: () => `a${assetId++}` };
  await document.fonts?.ready;
  const w = el.offsetWidth,
    h = el.offsetHeight;
  const layers = await layersFor(node, el, { x: 0, y: 0, w, h }, ctx, () => ++layerId, true);
  const built: LottieJson = {
    v: '5.12.0',
    fr: fps,
    ip: 0,
    op: frames,
    w: Math.round(w),
    h: Math.round(h),
    nm: node.name ?? node.id,
    ddd: 0,
    assets: ctx.assets,
    layers,
    markers: [],
    meta: { g: 'Michelangelo' },
  };
  // Players change the data they are given; a plain copy shares no objects between layers.
  const json: LottieJson = JSON.parse(JSON.stringify(built));
  return { json, warnings: [...warnings], autoDuration };
}
