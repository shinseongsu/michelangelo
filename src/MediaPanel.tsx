import { useRef, useState } from 'react';
import { NumberField, Section } from './fields';
import type { DesignNode, Media } from './doc';
import { isMedia, MEDIA_FITS, MEDIA_LABEL, mediaOptions, readFileAsSrc } from './media';
import type { MediaType } from './media';

const ACCEPT: Record<MediaType | 'image', string> = {
  image: 'image/png,image/apng,image/gif,image/webp,image/jpeg,image/svg+xml,image/avif',
  video: 'video/mp4,video/webm,video/quicktime',
  lottie: '.json,application/json',
  rive: '.riv',
};
const FIT_LABEL = { cover: '채우기 (Cover)', contain: '맞추기 (Contain)', fill: '늘이기 (Fill)' } as const;

function Toggle({ label, on, onChange }: { label: string; on: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="prop-row">
      <span>{label}</span>
      <button role="switch" aria-checked={on} aria-label={label} className={`toggle ${on ? 'on' : ''}`} onClick={() => onChange(!on)} />
      <i />
    </div>
  );
}

function TextRow({ label, value, placeholder, onChange }: { label: string; value: string; placeholder?: string; onChange: (v: string) => void }) {
  return (
    <div className="prop-row">
      <span>{label}</span>
      <input className="text-input" aria-label={label} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
      <i />
    </div>
  );
}

/** Source of an image or media layer: a URL, or a picked file embedded in the design. */
export function SourceField({ node, onChange }: { node: DesignNode; onChange: (src: string) => void }) {
  const input = useRef<HTMLInputElement>(null);
  const [note, setNote] = useState<string | null>(null);
  const kind = node.type === 'image' ? 'image' : isMedia(node.type) ? node.type : null;
  if (!kind) return null;
  const embedded = node.src?.startsWith('data:');
  const size = embedded ? Math.round((node.src!.length * 3) / 4 / 1024) : 0;
  return (
    <>
      <div className="media-src">
        <input
          className="text-input"
          aria-label={`${kind === 'image' ? '이미지' : MEDIA_LABEL[kind]} URL`}
          placeholder={kind === 'lottie' ? 'https://…/animation.json' : kind === 'rive' ? 'https://…/file.riv' : 'https://…'}
          value={embedded ? `내장 파일 (${size >= 1024 ? `${(size / 1024).toFixed(1)}MB` : `${size}KB`})` : (node.src ?? '')}
          readOnly={embedded}
          onFocus={(e) => embedded && e.currentTarget.select()}
          onChange={(e) => onChange(e.target.value)}
        />
        <button className="wide-btn" onClick={() => input.current?.click()}>
          파일…
        </button>
        {embedded && (
          <button className="wide-btn" aria-label="내장 파일 제거" onClick={() => onChange('')}>
            지우기
          </button>
        )}
      </div>
      <input
        ref={input}
        type="file"
        hidden
        accept={ACCEPT[kind]}
        onChange={async (e) => {
          const file = e.target.files?.[0];
          e.target.value = '';
          if (!file) return;
          try {
            onChange(await readFileAsSrc(file, kind));
            setNote(file.size > 5 * 1024 * 1024 ? '큰 파일은 디자인 파일과 내보낸 사이트를 무겁게 합니다. 가능하면 URL을 쓰세요.' : null);
          } catch {
            setNote('파일을 읽지 못했습니다');
          }
        }}
      />
      {note && <p className="muted media-note">{note}</p>}
      {kind === 'image' && <p className="muted media-note">PNG·APNG·GIF·WebP·SVG. 움직이는 APNG·GIF·WebP는 그대로 재생됩니다.</p>}
    </>
  );
}

/** Playback settings of a video, Lottie, or Rive layer. */
export function MediaSection({ node, patch }: { node: DesignNode; patch: (change: Partial<DesignNode>) => void }) {
  if (!isMedia(node.type)) return null;
  const o = mediaOptions(node);
  const set = (change: Partial<Media>) => {
    const media: Record<string, unknown> = { ...node.media, ...change };
    for (const k of Object.keys(media)) if (media[k] === undefined || media[k] === '') delete media[k];
    patch({ media: Object.keys(media).length ? (media as Media) : undefined });
  };
  return (
    <Section title={MEDIA_LABEL[node.type]} icon={node.type}>
      <SourceField node={node} onChange={(src) => patch({ src })} />
      <Toggle label="자동 재생" on={o.autoplay} onChange={(v) => set({ autoplay: v ? undefined : false })} />
      {node.type !== 'rive' && <Toggle label="반복" on={o.loop} onChange={(v) => set({ loop: v ? undefined : false })} />}
      {node.type === 'video' && (
        <>
          <Toggle label="음소거" on={o.muted} onChange={(v) => set({ muted: v ? undefined : false })} />
          <Toggle label="컨트롤" on={o.controls} onChange={(v) => set({ controls: v || undefined })} />
        </>
      )}
      <div className="prop-row">
        <span>맞춤</span>
        <select aria-label="맞춤" value={o.fit} onChange={(e) => set({ fit: e.target.value as Media['fit'] })}>
          {MEDIA_FITS.map((f) => (
            <option key={f} value={f}>
              {FIT_LABEL[f]}
            </option>
          ))}
        </select>
        <i />
      </div>
      {node.type !== 'rive' && (
        <NumberField label="속도" value={o.speed} min={0.1} step={0.1} onChange={(v) => set({ speed: v === 1 ? undefined : Math.max(0.1, v) })} />
      )}
      {node.type === 'video' && (
        <TextRow label="포스터" value={node.media?.poster ?? ''} placeholder="https://…/poster.jpg" onChange={(v) => set({ poster: v })} />
      )}
      {node.type === 'rive' && (
        <>
          <TextRow label="아트보드" value={node.media?.artboard ?? ''} placeholder="기본" onChange={(v) => set({ artboard: v })} />
          <TextRow label="상태 머신" value={node.media?.stateMachine ?? ''} placeholder="없음" onChange={(v) => set({ stateMachine: v })} />
          <TextRow label="애니메이션" value={node.media?.animation ?? ''} placeholder="기본" onChange={(v) => set({ animation: v })} />
        </>
      )}
      {node.type === 'video' && !o.muted && o.autoplay && <p className="muted media-note">소리가 켜진 비디오는 브라우저가 자동 재생을 막을 수 있습니다.</p>}
    </Section>
  );
}
