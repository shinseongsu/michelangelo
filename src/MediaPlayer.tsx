import { useEffect, useRef, useState } from 'react';
import type { DesignNode } from './doc';
import { isMedia, lottieAspect, MEDIA_LABEL, mediaOptions, mediaSrc } from './media';
import type { MediaOptions } from './media';
import riveWasm from '@rive-app/canvas/rive.wasm?url';
import { isCanvasMoving, onCanvasMoving } from './canvasActivity';

/**
 * Plays a video, Lottie, or Rive layer on the canvas with the players bundled in the editor, so it works offline.
 * Lottie uses the light build, which never evaluates expressions inside the file.
 */
export function MediaPlayer({ node, still = false }: { node: DesignNode; still?: boolean }) {
  const src = mediaSrc(node);
  const opts = mediaOptions(node);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => setFailed(null), [src]);
  if (!isMedia(node.type)) return null;
  if (!src || failed) return <Placeholder label={MEDIA_LABEL[node.type]} note={failed ?? (node.src ? '지원하지 않는 주소입니다' : '소스 없음')} />;
  const key = `${src.length}:${src.slice(0, 64)}:${src.slice(-32)}`;
  if (node.type === 'video') {
    return (
      <video
        key={key}
        className="fill"
        src={src}
        poster={opts.poster}
        autoPlay={opts.autoplay && !still}
        loop={opts.loop}
        muted
        playsInline
        style={{ objectFit: opts.fit }}
        onError={() => setFailed('비디오를 불러오지 못했습니다')}
        ref={(v) => {
          if (v) v.playbackRate = opts.speed;
        }}
      />
    );
  }
  return node.type === 'lottie' ? (
    <Lottie key={key} src={src} opts={opts} still={still} onError={setFailed} />
  ) : (
    <Rive key={key} src={src} opts={opts} still={still} onError={setFailed} />
  );
}

function Placeholder({ label, note }: { label: string; note: string }) {
  return (
    <div className="fill media-placeholder">
      <strong>{label}</strong>
      <span>{note}</span>
    </div>
  );
}

interface PlayerProps {
  src: string;
  opts: MediaOptions;
  still: boolean;
  onError: (message: string) => void;
}

/**
 * Parsed Lottie files by source. Frames far off screen leave the DOM and come back as the view moves, and parsing a
 * large Lottie (tens of MB with its pictures) again each time stalled the canvas. lottie-web prepares the data once
 * and marks it done, so players can share it.
 */
const lottieCache = new Map<string, Promise<unknown>>();
function lottieData(src: string) {
  let hit = lottieCache.get(src);
  if (!hit) {
    hit = fetch(src).then((r) => r.json());
    hit.catch(() => lottieCache.delete(src));
    lottieCache.set(src, hit);
    // Keep the most recent few dozen.
    if (lottieCache.size > 40) lottieCache.delete(lottieCache.keys().next().value!);
  }
  return hit;
}

function Lottie({ src, opts, still, onError }: PlayerProps) {
  const ref = useRef<HTMLDivElement>(null);
  const settings = JSON.stringify([opts.autoplay, opts.loop, opts.speed, opts.fit, still]);
  useEffect(() => {
    let dead = false;
    let anim: { destroy(): void } | undefined;
    let stopWatching = () => {};
    Promise.all([import('lottie-web/build/player/lottie_light'), lottieData(src)])
      .then(([mod, data]) => {
        if (dead || !ref.current) return;
        const lottie = mod.default;
        const a = lottie.loadAnimation({
          container: ref.current,
          renderer: 'svg',
          loop: opts.loop,
          autoplay: opts.autoplay && !still,
          animationData: data,
          rendererSettings: { preserveAspectRatio: lottieAspect(opts.fit) },
        });
        a.setSpeed(opts.speed);
        anim = a;
        // An autoplaying Lottie plays only while it is on screen and the canvas is not being panned or zoomed.
        if (opts.autoplay && !still) {
          let onScreen = true;
          const update = () => (onScreen && !isCanvasMoving() ? a.play() : a.pause());
          const io = new IntersectionObserver(([entry]) => {
            onScreen = entry.isIntersecting;
            update();
          });
          io.observe(ref.current);
          const offMoving = onCanvasMoving(update);
          stopWatching = () => {
            io.disconnect();
            offMoving();
          };
        }
      })
      .catch(() => {
        if (!dead) onError('Lottie JSON을 불러오지 못했습니다');
      });
    return () => {
      dead = true;
      stopWatching();
      anim?.destroy();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src, settings]);
  return <div ref={ref} className="fill" />;
}

function Rive({ src, opts, still, onError }: PlayerProps) {
  const ref = useRef<HTMLCanvasElement>(null);
  const settings = JSON.stringify([opts.autoplay, opts.fit, opts.artboard, opts.stateMachine, opts.animation, still]);
  useEffect(() => {
    let dead = false;
    let rive: { cleanup(): void; resizeDrawingSurfaceToCanvas(): void } | undefined;
    let observer: ResizeObserver | undefined;
    Promise.all([import('@rive-app/canvas'), fetch(src).then((r) => r.arrayBuffer())])
      .then(([R, buffer]) => {
        if (dead || !ref.current) return;
        R.RuntimeLoader.setWasmUrl(riveWasm);
        const canvas = ref.current;
        const r = new R.Rive({
          canvas,
          buffer,
          artboard: opts.artboard,
          stateMachines: opts.stateMachine,
          animations: opts.animation,
          autoplay: opts.autoplay && !still,
          layout: new R.Layout({ fit: opts.fit as never, alignment: R.Alignment.Center }),
          onLoad: () => r.resizeDrawingSurfaceToCanvas(),
          onLoadError: () => {
            if (!dead) onError('Rive 파일을 불러오지 못했습니다');
          },
        });
        rive = r;
        observer = new ResizeObserver(() => r.resizeDrawingSurfaceToCanvas());
        observer.observe(canvas);
      })
      .catch(() => {
        if (!dead) onError('Rive 파일을 불러오지 못했습니다');
      });
    return () => {
      dead = true;
      observer?.disconnect();
      rive?.cleanup();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src, settings]);
  return <canvas ref={ref} className="fill" />;
}
