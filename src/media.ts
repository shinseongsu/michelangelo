import { rust } from './core';
import type { DesignNode, Media, NodeType } from './doc';

/** Layers that play something: a video file, a Lottie animation (JSON), or a Rive file (.riv). */
export const MEDIA_TYPES = ['video', 'lottie', 'rive'] as const;
export type MediaType = (typeof MEDIA_TYPES)[number];
export const isMedia = (type: NodeType): type is MediaType => (MEDIA_TYPES as readonly string[]).includes(type);

/** Where each kind may come from: a web address, or a file embedded as a `data:` URL. */
export const MEDIA_SRC: Record<MediaType, RegExp> = {
  video: /^(https?:|data:video\/)/i,
  lottie: /^(https?:|data:application\/json[;,])/i,
  rive: /^(https?:|data:application\/octet-stream[;,])/i,
};
/** The MIME type an embedded file of each kind is stored with. */
export const MEDIA_MIME: Record<MediaType, string> = { video: 'video/mp4', lottie: 'application/json', rive: 'application/octet-stream' };
export const MEDIA_LABEL: Record<MediaType, string> = { video: '비디오', lottie: 'Lottie', rive: 'Rive' };
export const MEDIA_FITS = ['cover', 'contain', 'fill'] as const;

export interface MediaOptions {
  autoplay: boolean;
  loop: boolean;
  muted: boolean;
  controls: boolean;
  fit: (typeof MEDIA_FITS)[number];
  speed: number;
  poster?: string;
  artboard?: string;
  stateMachine?: string;
  animation?: string;
}

/** Media rules only read how a source starts; the rest of an embedded file stays in the page. */
const head = (s: string) => s.trim().slice(0, 64);

/** A media layer's playback settings with their defaults filled in (the core's `media::media_options`). */
export function mediaOptions(node: Pick<DesignNode, 'type' | 'media'>): MediaOptions {
  const m: Media = node.media && typeof node.media === 'object' ? node.media : {};
  const poster = typeof m.poster === 'string' ? m.poster : undefined;
  const out = rust<Omit<MediaOptions, 'poster'> & { poster: boolean }>('media_options', {
    node: { type: node.type, media: { ...m, poster: poster === undefined ? undefined : head(poster) } },
  });
  return { ...out, poster: out.poster ? poster!.trim() : undefined } as MediaOptions;
}

/** The layer's source if it is one its kind may use. */
export function mediaSrc(node: Pick<DesignNode, 'type' | 'src'>): string | undefined {
  const src = node.src?.trim();
  return src && isMedia(node.type) && rust<boolean>('media_src_ok', { type: node.type, src: head(src) }) ? src : undefined;
}

/** Lottie's SVG `preserveAspectRatio` for a fit. */
export const lottieAspect = (fit: MediaOptions['fit']): string => rust('lottie_aspect', { fit });

/** Reads a picked file as a `data:` URL stored under the MIME type its kind expects. */
export function readFileAsSrc(file: File, kind: MediaType | 'image'): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error);
    reader.onload = () => {
      const url = String(reader.result);
      const base64 = url.slice(url.indexOf(',') + 1);
      const mime =
        kind === 'image'
          ? file.type.startsWith('image/')
            ? file.type
            : 'image/png'
          : kind === 'video' && file.type.startsWith('video/')
            ? file.type
            : MEDIA_MIME[kind];
      resolve(`data:${mime};base64,${base64}`);
    };
    reader.readAsDataURL(file);
  });
}
