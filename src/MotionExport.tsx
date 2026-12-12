import { useEffect, useRef, useState } from 'react';
import type { DesignDoc, DesignNode } from './doc';
import { newId } from './doc';
import { Icon } from './Icons';
import { frameToLottie, motionLength } from './lottie';
import { canEncode, renderVideo, VIDEO_FORMATS } from './motionRender';
import type { VideoFormat } from './motionRender';
import { transport } from './transport';
import type { Store } from './useDesignDoc';

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type LottieJson = Record<string, any>;

const FPS = [24, 30, 60];

const toBase64 = (bytes: Uint8Array) => {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
};
const fileName = (name: string, ext: string) => `${(name.trim() || 'motion').replace(/[\\/:*?"<>|]+/g, '-')}.${ext}`;
const sizeLabel = (n: number) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)}MB` : `${Math.max(1, Math.round(n / 1024))}KB`);

interface Props {
  doc: DesignDoc;
  /** The frame to export, as shown on the canvas (resolved view). */
  frame: DesignNode;
  /** Its top-level frame, next to which an added Lottie layer is placed. */
  top: DesignNode;
  page: string;
  store: Store;
  onClose: () => void;
  onNotice: (text: string) => void;
}

/** Turns a frame and its motion into Lottie, and the Lottie into MP4, WebM, GIF, or APNG. */
export function MotionExport({ doc: _doc, frame, top, page, store, onClose, onNotice }: Props) {
  const auto = motionLength(frame);
  const [fps, setFps] = useState(30);
  const [duration, setDuration] = useState(auto);
  const [scale, setScale] = useState(1);
  const [format, setFormat] = useState<VideoFormat>('mp4');
  const [supported, setSupported] = useState<Record<string, boolean>>({});
  const [result, setResult] = useState<{ json: LottieJson; warnings: string[]; bytes: number } | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState<{ label: string; done: number; total: number } | null>(null);
  const abort = useRef<AbortController | null>(null);
  const previewRef = useRef<HTMLDivElement>(null);

  // Converting reads the canvas, so it runs again whenever the settings change.
  useEffect(() => {
    let dead = false;
    setError('');
    frameToLottie(frame, { fps, duration })
      .then((r) => {
        if (!dead) setResult({ json: r.json, warnings: r.warnings, bytes: JSON.stringify(r.json).length });
      })
      .catch((e) => {
        if (!dead) setError(String(e?.message ?? e));
      });
    return () => {
      dead = true;
    };
  }, [frame, fps, duration]);

  useEffect(() => {
    if (!result) return;
    const w = result.json.w * scale,
      h = result.json.h * scale;
    Promise.all(VIDEO_FORMATS.map(async (f) => [f.id, await canEncode(f.id, w, h).catch(() => false)] as const)).then((list) =>
      setSupported(Object.fromEntries(list)),
    );
  }, [result, scale]);

  // A live preview of the Lottie with the light player, as the site would play it.
  useEffect(() => {
    if (!result || !previewRef.current) return;
    let anim: { destroy(): void } | undefined;
    let dead = false;
    import('lottie-web/build/player/lottie_light').then(({ default: lottie }) => {
      if (dead || !previewRef.current) return;
      anim = lottie.loadAnimation({ container: previewRef.current, renderer: 'svg', loop: true, autoplay: true, animationData: structuredClone(result.json) });
    });
    return () => {
      dead = true;
      anim?.destroy();
    };
  }, [result]);

  const jsonBytes = () => new TextEncoder().encode(JSON.stringify(result!.json));
  const done = (path: string | undefined, err?: string) => {
    if (err) setError(err);
    else if (path) {
      onNotice(`내보냄: ${path}`);
      onClose();
    }
  };

  const saveJson = async () => {
    const r = await transport.exportFile(fileName(frame.name ?? frame.id, 'json'), jsonBytes(), 'application/json');
    done(r.path, r.error);
  };

  const addLayer = () => {
    const current = store.get();
    const node: DesignNode = {
      id: newId('lottie'),
      type: 'lottie',
      name: `${frame.name ?? frame.id} 모션`,
      x: top.x + top.width + 80,
      y: top.y,
      width: result!.json.w,
      height: result!.json.h,
      src: `data:application/json;base64,${toBase64(jsonBytes())}`,
      ...(current.pages?.length && { page }),
    };
    store.commit({ ...current, nodes: [...current.nodes, node] });
    onNotice(`Lottie 레이어 추가: ${node.name}`);
    onClose();
  };

  const saveVideo = async () => {
    const f = VIDEO_FORMATS.find((x) => x.id === format)!;
    abort.current = new AbortController();
    setError('');
    setBusy({ label: `${f.label} 만드는 중`, done: 0, total: result!.json.op });
    try {
      const bytes = await renderVideo(result!.json, {
        format,
        scale,
        signal: abort.current.signal,
        onProgress: (d, t) => setBusy({ label: `${f.label} 만드는 중`, done: d, total: t }),
      });
      setBusy({ label: '저장하는 중', done: 1, total: 1 });
      const r = await transport.exportFile(fileName(frame.name ?? frame.id, f.ext), bytes, f.mime);
      done(r.path, r.error);
    } catch (e) {
      if ((e as Error)?.name !== 'AbortError') setError(`만들지 못했습니다: ${String((e as Error)?.message ?? e)}`);
    } finally {
      setBusy(null);
      abort.current = null;
    }
  };

  const frames = result?.json.op ?? 0;
  const heavy = format === 'apng' || format === 'gif' ? frames * (result?.json.w ?? 0) * (result?.json.h ?? 0) * scale * scale > 4e8 : false;

  return (
    <div className="motion-export" role="dialog" aria-label="모션 내보내기" onKeyDown={(e) => e.key === 'Escape' && !busy && onClose()}>
      <div className="motion-panel">
        <header>
          <h2>모션 내보내기 · {frame.name ?? frame.id}</h2>
          <button className="icon-btn" aria-label="닫기" disabled={Boolean(busy)} onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="motion-body">
          <div className="motion-preview" style={{ aspectRatio: result ? `${result.json.w} / ${result.json.h}` : undefined }}>
            <div ref={previewRef} className="motion-preview-player" />
            {!result && !error && <span className="muted">변환 중…</span>}
          </div>
          <div className="motion-settings">
            <div className="prop-row">
              <span>길이</span>
              <div className="motion-duration">
                <input
                  className="text-input"
                  aria-label="길이 (초)"
                  type="number"
                  min={0.1}
                  max={60}
                  step={0.1}
                  value={Math.round(duration / 100) / 10}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (Number.isFinite(v) && v > 0) setDuration(Math.min(60_000, Math.round(v * 1000)));
                  }}
                />
                <span className="muted">초</span>
                {duration !== auto && (
                  <button className="wide-btn" onClick={() => setDuration(auto)}>
                    자동 {(auto / 1000).toFixed(1)}초
                  </button>
                )}
              </div>
              <i />
            </div>
            <div className="prop-row">
              <span>프레임</span>
              <div className="segmented">
                {FPS.map((f) => (
                  <button key={f} className={fps === f ? 'active' : ''} onClick={() => setFps(f)}>
                    {f}fps
                  </button>
                ))}
              </div>
              <i />
            </div>
            {result && (
              <p className="muted media-note">
                {result.json.w}×{result.json.h} · {frames}프레임 · Lottie {sizeLabel(result.bytes)}
              </p>
            )}

            <h3>Lottie</h3>
            <div className="motion-actions">
              <button className="wide-btn" disabled={!result || Boolean(busy)} onClick={saveJson}>
                JSON 저장
              </button>
              <button className="wide-btn" disabled={!result || Boolean(busy)} onClick={addLayer}>
                Lottie 레이어로 추가
              </button>
            </div>

            <h3>동영상 · 움직이는 이미지</h3>
            <div className="segmented">
              {VIDEO_FORMATS.map((f) => (
                <button
                  key={f.id}
                  className={format === f.id ? 'active' : ''}
                  disabled={supported[f.id] === false}
                  title={supported[f.id] === false ? '이 앱의 WebKit에서 이 형식을 인코딩할 수 없습니다' : undefined}
                  onClick={() => setFormat(f.id)}
                >
                  {f.label}
                </button>
              ))}
            </div>
            <div className="prop-row">
              <span>배율</span>
              <div className="segmented">
                {[1, 2].map((s) => (
                  <button key={s} className={scale === s ? 'active' : ''} onClick={() => setScale(s)}>
                    {s}x
                  </button>
                ))}
              </div>
              <i />
            </div>
            {result && (
              <p className="muted media-note">
                {Math.round((result.json.w * scale) / 2) * 2}×{Math.round((result.json.h * scale) / 2) * 2}
                {format === 'apng' ? ' · 투명 배경 유지' : format === 'gif' ? ' · 256색' : ''}
              </p>
            )}
            {heavy && <p className="muted media-note">프레임이 많아 파일이 커지고 시간이 걸립니다. 길이·fps·배율을 줄여 보세요.</p>}
            {busy ? (
              <div className="motion-progress">
                <progress value={busy.done} max={busy.total} />
                <span>
                  {busy.label} {busy.total > 1 ? `${busy.done}/${busy.total}` : ''}
                </span>
                <button className="wide-btn" onClick={() => abort.current?.abort()}>
                  취소
                </button>
              </div>
            ) : (
              <button className="primary motion-go" disabled={!result || supported[format] === false} onClick={saveVideo}>
                {VIDEO_FORMATS.find((f) => f.id === format)!.label} 저장
              </button>
            )}

            {error && (
              <p className="motion-error" role="alert">
                {error}
              </p>
            )}
            {result && result.warnings.length > 0 && (
              <details className="motion-warnings">
                <summary>빠지거나 바뀌는 것 {result.warnings.length}개</summary>
                <ul>
                  {result.warnings.map((w) => (
                    <li key={w}>{w}</li>
                  ))}
                </ul>
              </details>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

/** The frame to export for a selection: the selected frame or instance, else its page frame, else the first frame shown. */
export function motionTarget(
  view: DesignNode[],
  selection: string[],
  visible: Set<string>,
  findPath: (nodes: DesignNode[], id: string) => DesignNode[] | undefined,
) {
  const path = selection[0] ? findPath(view, selection[0]) : undefined;
  const picked = path?.at(-1);
  const top = path?.[0] ?? view.find((n) => visible.has(n.id) && n.type === 'frame' && !n.hidden);
  if (!top) return null;
  const frame = picked && (picked.type === 'frame' || picked.type === 'instance') ? picked : top;
  return { frame, top };
}
