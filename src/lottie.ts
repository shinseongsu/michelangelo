/**
 * Turns a frame on the canvas into a Lottie animation.
 *
 * Layout, colors, and text positions are measured from the canvas DOM, so the result matches what the editor draws
 * (stacks, hug sizes, instances, and wrapping included). Motion comes from the layers' `appear`, `loop`, and
 * `textEffect`, sampled frame by frame with the same curves the site uses (springs included) and then thinned out.
 *
 * - frame → precomp (clips to its size), with its fill and border as a shape layer under its children
 * - rectangle / ellipse → shape layer (solid or linear-gradient fill, border as stroke, corner radius)
 * - text, image, video and Rive frames → image layers rendered at 2x, so they need no fonts or players
 */
import type { Appear, DesignNode, MotionValues, Transition } from './doc';
import { nodeElement } from './dom';
import { appearFrom, cleanValues, easePoints, springSamples } from './motion';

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
const TAIL = 400;
const MAX_MS = 60_000;

// ---------- curves ----------

/** Progress 0..1 (springs may overshoot) of a transition at `u` = elapsed / duration. */
interface Curve {
  duration: number;
  delay: number;
  at: (u: number) => number;
}

function cubicBezier([x1, y1, x2, y2]: [number, number, number, number]) {
  const bx = (s: number) => 3 * x1 * s * (1 - s) ** 2 + 3 * x2 * s * s * (1 - s) + s ** 3;
  const by = (s: number) => 3 * y1 * s * (1 - s) ** 2 + 3 * y2 * s * s * (1 - s) + s ** 3;
  return (x: number) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let lo = 0,
      hi = 1,
      s = x;
    for (let i = 0; i < 40; i++) {
      s = (lo + hi) / 2;
      if (bx(s) < x) lo = s;
      else hi = s;
    }
    return by(s);
  };
}

function curve(t: Transition | undefined, fallback: Transition): Curve {
  const tr = t && typeof t === 'object' ? t : fallback;
  const delay = Math.max(0, Number.isFinite(tr.delay) ? tr.delay! : 0);
  if (tr.type === 'instant') return { duration: 0, delay, at: () => 1 };
  if (tr.type === 'ease') {
    const f = cubicBezier(easePoints(tr.ease));
    return { duration: Math.max(0, Number.isFinite(tr.duration) ? tr.duration! : 300), delay, at: f };
  }
  const { seconds, values } = springSamples(tr, 240);
  return {
    duration: Math.round(seconds * 1000),
    delay,
    at: (u) => {
      if (u <= 0) return 0;
      if (u >= 1) return 1;
      const i = u * (values.length - 1);
      const k = Math.floor(i);
      return values[k] + (values[k + 1] - values[k]) * (i - k);
    },
  };
}

const SPRING: Transition = { type: 'spring', stiffness: 400, damping: 30, mass: 1 };

function appearCurve(a: Appear): Curve {
  if (a.transition) {
    const c = curve(a.transition, SPRING);
    return a.delay !== undefined && a.transition.delay === undefined ? { ...c, delay: Math.max(0, a.delay) } : c;
  }
  return curve({ type: 'ease', ease: [0.2, 0.7, 0.2, 1], duration: a.duration ?? 600, delay: a.delay ?? 0 }, SPRING);
}

// ---------- motion of one layer ----------

interface Pose {
  opacity: number;
  x: number;
  y: number;
  scale: number;
  rotate: number;
  skew: number;
}
const REST: Pose = { opacity: 1, x: 0, y: 0, scale: 1, rotate: 0, skew: 0 };
const toPose = (v: MotionValues): Pose => ({
  opacity: v.opacity ?? 1,
  x: v.x ?? 0,
  y: v.y ?? 0,
  scale: v.scale ?? 1,
  rotate: v.rotate ?? 0,
  skew: v.skew ?? 0,
});
const lerp = (a: Pose, b: Pose, p: number): Pose => ({
  opacity: a.opacity + (b.opacity - a.opacity) * p,
  x: a.x + (b.x - a.x) * p,
  y: a.y + (b.y - a.y) * p,
  scale: a.scale + (b.scale - a.scale) * p,
  rotate: a.rotate + (b.rotate - a.rotate) * p,
  skew: a.skew + (b.skew - a.skew) * p,
});
/** Appear and loop run together, as in the site: offsets add, opacity and scale multiply. */
const combine = (a: Pose, b: Pose): Pose => ({
  opacity: a.opacity * b.opacity,
  x: a.x + b.x,
  y: a.y + b.y,
  scale: a.scale * b.scale,
  rotate: a.rotate + b.rotate,
  skew: a.skew + b.skew,
});

interface Motion {
  at: (ms: number) => Pose;
  end: number;
  cycle?: { start: number; length: number };
}

function motionOf(node: DesignNode, warn: (m: string) => void): Motion | null {
  const parts: Motion[] = [];
  const name = node.name ?? node.id;
  const check3d = (v: MotionValues) => {
    if (v.rotateX || v.rotateY) warn(`${name}: 3D 회전(rotateX/rotateY)은 Lottie에서 빠집니다`);
  };

  const startFrom = (from: MotionValues, c: Curve) => {
    check3d(from);
    const pose = toPose(from);
    parts.push({ end: c.delay + c.duration, at: (ms) => (ms <= c.delay ? pose : lerp(pose, REST, c.at(c.duration ? (ms - c.delay) / c.duration : 1))) });
  };
  if (node.appear && !['scrollDown', 'scrollUp'].includes(node.appear.trigger)) {
    startFrom(appearFrom(node.appear), appearCurve(node.appear));
    if (node.appear.trigger !== 'load') warn(`${name}: 스크롤 등장 효과는 처음부터 재생됩니다`);
  }
  if (node.textEffect && node.type === 'text') {
    const t = node.textEffect;
    startFrom(t.initial ? cleanValues(t.initial) : { opacity: 0, y: 12 }, curve(t.transition, SPRING));
    warn(`${name}: 글자 효과는 글자별이 아니라 레이어 전체로 재생됩니다`);
  }
  if (node.loop?.to) {
    const to = cleanValues(node.loop.to);
    check3d(to);
    const c = curve(node.loop.transition, { type: 'ease', ease: 'easeInOut', duration: 1000 });
    const length = c.duration || 1000;
    const mirror = node.loop.type === 'mirror';
    const target = toPose(to);
    parts.push({
      end: c.delay + length * (mirror ? 2 : 1),
      cycle: { start: c.delay, length: length * (mirror ? 2 : 1) },
      at: (ms) => {
        if (ms <= c.delay) return REST;
        const n = (ms - c.delay) / length;
        const i = Math.floor(n);
        const u = n - i;
        return lerp(REST, target, c.at(mirror && i % 2 === 1 ? 1 - u : u));
      },
    });
  }
  if (node.ticker) warn(`${name}: 티커는 Lottie에서 빠집니다`);
  if (node.machine || node.interactions?.length || node.hoverState) warn(`${name}: 탭·호버·딜레이 베리언트 인터랙션은 Lottie에서 빠집니다`);
  if (!parts.length) return null;
  return {
    end: Math.max(...parts.map((p) => p.end)),
    cycle: parts.find((p) => p.cycle)?.cycle,
    at: (ms) => parts.reduce((pose, p) => combine(pose, p.at(ms)), REST),
  };
}

// ---------- keyframes ----------

const r3 = (v: number) => Math.round(v * 1000) / 1000;

/** Frame-by-frame values thinned to the keyframes needed to stay within `eps` (Ramer–Douglas–Peucker). */
function animated(values: number[][], eps: number): Json {
  const same = values.every((v) => v.every((x, k) => Math.abs(x - values[0][k]) < 1e-6));
  if (same) return { a: 0, k: values[0].length === 1 ? r3(values[0][0]) : values[0].map(r3) };
  const keep = new Set<number>([0, values.length - 1]);
  const stack: [number, number][] = [[0, values.length - 1]];
  while (stack.length) {
    const [a, b] = stack.pop()!;
    let worst = -1,
      at = -1;
    for (let i = a + 1; i < b; i++) {
      const p = (i - a) / (b - a);
      const d = Math.max(...values[i].map((x, k) => Math.abs(x - (values[a][k] + (values[b][k] - values[a][k]) * p))));
      if (d > worst) {
        worst = d;
        at = i;
      }
    }
    if (worst > eps) {
      keep.add(at);
      stack.push([a, at], [at, b]);
    }
  }
  const frames = [...keep].sort((x, y) => x - y);
  const dims = values[0].length;
  const ease = () => ({ i: { x: Array(dims).fill(1), y: Array(dims).fill(1) }, o: { x: Array(dims).fill(0), y: Array(dims).fill(0) } });
  return { a: 1, k: frames.map((f, j) => (j < frames.length - 1 ? { t: f, s: values[f].map(r3), ...ease() } : { t: f, s: values[f].map(r3) })) };
}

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

function transform(box: Box, opacity: number, motion: Motion | null, ctx: Ctx): Json {
  const cx = box.x + box.w / 2,
    cy = box.y + box.h / 2;
  const sample = (fn: (p: Pose) => number[]) => {
    const out: number[][] = [];
    for (let f = 0; f <= ctx.frames; f++) out.push(fn(motion ? motion.at((f / ctx.fps) * 1000) : REST));
    return out;
  };
  return {
    o: animated(
      sample((p) => [Math.max(0, Math.min(1, p.opacity * opacity)) * 100]),
      0.2,
    ),
    r: animated(
      sample((p) => [p.rotate]),
      0.05,
    ),
    p: animated(
      sample((p) => [cx + p.x, cy + p.y, 0]),
      0.05,
    ),
    a: { a: 0, k: [r3(box.w / 2), r3(box.h / 2), 0] },
    s: animated(
      sample((p) => [p.scale * 100, p.scale * 100, 100]),
      0.05,
    ),
    sk: animated(
      sample((p) => [p.skew]),
      0.05,
    ),
    sa: { a: 0, k: 0 },
  };
}

function baseLayer(node: DesignNode, ty: number, box: Box, opacity: number, motion: Motion | null, ctx: Ctx, ind: number): Json {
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
  const motion = motionOf(node, ctx.warn);
  if (cs.transform && cs.transform !== 'none') ctx.warn(`${name}: 디자인에 넣은 transform 스타일은 빠집니다`);

  if (node.type === 'frame' || node.type === 'instance' || node.children?.length) {
    const children = (node.children ?? []).filter((c) => !c.hidden);
    const clips = root || ['hidden', 'clip'].includes(cs.overflowX) || ['hidden', 'clip'].includes(cs.overflowY);
    const m = clips ? 0 : SPILL;
    // The frame's own fill and border go under its children.
    const shapes = paint(el, node, box.w, box.h, ctx);
    const inner: Json[] = shapes.length
      ? [{ ...baseLayer({ ...node, name: `${name} 배경` }, 4, { x: m, y: m, w: box.w, h: box.h }, 1, null, ctx, ind()), shapes }]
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
export function motionLength(node: DesignNode): number {
  let end = 0,
    cycleEnd = 0;
  const visit = (n: DesignNode) => {
    if (n.hidden) return;
    const m = motionOf(n, () => {});
    if (m) {
      end = Math.max(end, m.end);
      if (m.cycle) cycleEnd = Math.max(cycleEnd, m.cycle.start + m.cycle.length);
    }
    n.children?.forEach(visit);
  };
  visit(node);
  if (!end) return 1000;
  // Loops get at least one full cycle, so the animation can repeat without a jump.
  return Math.min(MAX_MS, Math.max(end + (cycleEnd ? 0 : TAIL), cycleEnd));
}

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
