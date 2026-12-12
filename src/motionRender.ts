/**
 * Renders a Lottie animation frame by frame on a canvas and encodes it. Frames are drawn with `goToAndStop`, so the
 * output is exact and the same every time, however slow the machine.
 *
 * - MP4 (H.264) and WebM (VP9/VP8) use the browser's WebCodecs encoder through mediabunny.
 * - GIF uses gifenc (256 colors per frame); APNG uses UPNG (lossless, keeps transparency).
 */
export type VideoFormat = 'mp4' | 'webm' | 'gif' | 'apng';
export const VIDEO_FORMATS: { id: VideoFormat; label: string; mime: string; ext: string }[] = [
  { id: 'mp4', label: 'MP4', mime: 'video/mp4', ext: 'mp4' },
  { id: 'webm', label: 'WebM', mime: 'video/webm', ext: 'webm' },
  { id: 'gif', label: 'GIF', mime: 'image/gif', ext: 'gif' },
  { id: 'apng', label: 'APNG', mime: 'image/apng', ext: 'png' },
];

export interface RenderOptions {
  format: VideoFormat;
  /** Output size relative to the Lottie's own size. */
  scale: number;
  /** Behind transparent areas; APNG keeps them transparent when unset. */
  background?: string;
  onProgress?: (done: number, total: number) => void;
  signal?: AbortSignal;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type LottieJson = Record<string, any>;

/** Whether this browser can encode the format at this size. GIF and APNG always can. */
export async function canEncode(format: VideoFormat, width: number, height: number): Promise<boolean> {
  if (format === 'gif' || format === 'apng') return true;
  if (typeof VideoEncoder === 'undefined') return false;
  const { canEncodeVideo } = await import('mediabunny');
  const size = { width: even(width), height: even(height) };
  return format === 'mp4' ? canEncodeVideo('avc', size) : (await canEncodeVideo('vp9', size)) || canEncodeVideo('vp8', size);
}

const even = (n: number) => Math.max(2, Math.round(n / 2) * 2);

/** Plays the animation into a canvas, one frame per call of `draw`. */
async function player(json: LottieJson, width: number, height: number) {
  const lottie = (await import('lottie-web/build/player/lottie_light_canvas')).default;
  const surface = document.createElement('canvas');
  surface.width = width;
  surface.height = height;
  const ctx = surface.getContext('2d')!;
  // With a container, lottie-web draws on a canvas of its own; with only `context` it draws on ours.
  // `dpr: 1` keeps our size instead of multiplying it by the screen's pixel ratio.
  const anim = lottie.loadAnimation({
    renderer: 'canvas',
    loop: false,
    autoplay: false,
    animationData: JSON.parse(JSON.stringify(json)),
    rendererSettings: { context: ctx, clearCanvas: true, preserveAspectRatio: 'xMidYMid meet', dpr: 1 },
  } as Parameters<typeof lottie.loadAnimation>[0]);
  await new Promise<void>((resolve) => {
    let left = 2;
    const done = () => {
      if (--left === 0) resolve();
    };
    anim.addEventListener('DOMLoaded', done);
    // Image assets load on their own; frames drawn before that would miss them.
    if ((json.assets ?? []).some((a: LottieJson) => a.p)) anim.addEventListener('loaded_images', done);
    else done();
    setTimeout(resolve, 10_000);
  });
  anim.resize(width, height);
  return {
    surface,
    total: Math.max(1, Math.round(json.op - json.ip)),
    draw(frame: number) {
      anim.goToAndStop(frame, true);
    },
    destroy() {
      anim.destroy();
    },
  };
}

/** Renders `json` to the format and returns the file's bytes. */
export async function renderVideo(json: LottieJson, options: RenderOptions): Promise<Uint8Array> {
  const fps = json.fr || 30;
  const width = even(json.w * options.scale);
  const height = even(json.h * options.scale);
  const p = await player(json, width, height);
  // Frames are copied onto a canvas with the background, since video formats have no transparency.
  const out = document.createElement('canvas');
  out.width = width;
  out.height = height;
  const octx = out.getContext('2d', { willReadFrequently: options.format === 'gif' || options.format === 'apng' })!;
  const background = options.background ?? (options.format === 'apng' ? undefined : '#ffffff');
  const compose = (frame: number) => {
    p.draw(frame);
    octx.clearRect(0, 0, width, height);
    if (background) {
      octx.fillStyle = background;
      octx.fillRect(0, 0, width, height);
    }
    octx.drawImage(p.surface, 0, 0);
  };
  const check = () => {
    if (options.signal?.aborted) throw new DOMException('취소했습니다', 'AbortError');
  };
  const tick = () => new Promise((r) => setTimeout(r, 0));

  try {
    if (options.format === 'gif') {
      const { GIFEncoder, quantize, applyPalette } = await import('gifenc');
      const gif = GIFEncoder();
      for (let f = 0; f < p.total; f++) {
        check();
        compose(f);
        const { data } = octx.getImageData(0, 0, width, height);
        const palette = quantize(data, 256);
        gif.writeFrame(applyPalette(data, palette), width, height, { palette, delay: 1000 / fps });
        options.onProgress?.(f + 1, p.total);
        if (f % 4 === 0) await tick();
      }
      gif.finish();
      return gif.bytes();
    }
    if (options.format === 'apng') {
      const UPNG = (await import('upng-js')).default;
      const frames: ArrayBuffer[] = [];
      for (let f = 0; f < p.total; f++) {
        check();
        compose(f);
        frames.push(octx.getImageData(0, 0, width, height).data.buffer.slice(0));
        options.onProgress?.(f + 1, p.total);
        if (f % 4 === 0) await tick();
      }
      return new Uint8Array(
        UPNG.encode(
          frames,
          width,
          height,
          0,
          frames.map(() => Math.round(1000 / fps)),
        ),
      );
    }

    const mb = await import('mediabunny');
    const codec = options.format === 'mp4' ? 'avc' : (await mb.canEncodeVideo('vp9', { width, height })) ? 'vp9' : 'vp8';
    const target = new mb.BufferTarget();
    const output = new mb.Output({ format: options.format === 'mp4' ? new mb.Mp4OutputFormat({ fastStart: 'in-memory' }) : new mb.WebMOutputFormat(), target });
    const source = new mb.CanvasSource(out, { codec, bitrate: mb.QUALITY_HIGH, keyFrameInterval: 2 });
    output.addVideoTrack(source, { frameRate: fps });
    await output.start();
    try {
      for (let f = 0; f < p.total; f++) {
        check();
        compose(f);
        await source.add(f / fps, 1 / fps);
        options.onProgress?.(f + 1, p.total);
      }
      await output.finalize();
    } catch (e) {
      await output.cancel().catch(() => {});
      throw e;
    }
    return new Uint8Array(target.buffer!);
  } finally {
    p.destroy();
  }
}

/**
 * Draws one frame of `json` (the last by default, when appear effects have finished) as a JPEG or PNG no wider or
 * taller than `maxSize`, on `background`.
 */
export async function renderStill(
  json: LottieJson,
  {
    maxSize,
    background = '#ffffff',
    frame,
    type = 'image/jpeg',
    quality = 0.85,
  }: { maxSize: number; background?: string; frame?: number; type?: string; quality?: number },
): Promise<Uint8Array> {
  const scale = Math.min(1, maxSize / Math.max(json.w, json.h));
  const width = Math.max(1, Math.round(json.w * scale));
  const height = Math.max(1, Math.round(json.h * scale));
  const p = await player(json, width, height);
  try {
    p.draw(frame ?? p.total - 1);
    const out = document.createElement('canvas');
    out.width = width;
    out.height = height;
    const ctx = out.getContext('2d')!;
    ctx.fillStyle = background;
    ctx.fillRect(0, 0, width, height);
    ctx.drawImage(p.surface, 0, 0);
    const blob = await new Promise<Blob | null>((r) => out.toBlob(r, type, quality));
    if (!blob) throw new Error('이미지를 만들지 못했습니다');
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    p.destroy();
  }
}
