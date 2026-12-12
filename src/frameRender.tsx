import type { CSSProperties } from 'react';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import type { DesignDoc, DesignNode } from './doc';
import { frameToLottie } from './lottie';
import { isMedia } from './media';
import { MediaPlayer } from './MediaPlayer';
import { renderStill } from './motionRender';
import { nodeCss } from './render';
import { collectComponents, expand } from './resolve';
import { tokenVariables, viewportVariables } from './tokens';

/**
 * A picture (PNG) of one top-level frame of any version of the design, for the 기록 panel's pixel difference and the
 * MCP tool `diff_image`. The frame is drawn off screen with that version's components and design values, then turned
 * into a still the same way the start screen's cover and motion exports are (lottie.ts measures the drawn layers).
 * The copy sits inside `data-bp-root`, so the canvas's own lookups (`nodeElement`) never find it.
 */

function Tagged({ node, parent }: { node: DesignNode; parent?: DesignNode }) {
  return (
    <div data-node-id={node.id} style={nodeCss(node, parent) as CSSProperties}>
      {node.type === 'text' && node.text}
      {node.type === 'image' && <img src={node.src} alt="" draggable={false} className="fill" />}
      {isMedia(node.type) && <MediaPlayer node={node} still />}
      {node.children?.map((child) => (
        <Tagged key={child.id} node={child} parent={node} />
      ))}
    </div>
  );
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function renderFrame(doc: DesignDoc, frameId: string, maxSize = 800): Promise<Uint8Array> {
  const frame = doc.nodes.find((n) => n.id === frameId);
  if (!frame) throw new Error(`이 버전에 프레임 "${frameId}"이 없어요`);
  const [shown] = expand([frame], collectComponents(doc.nodes));
  const node = { ...shown, x: 0, y: 0 };
  const host = document.createElement('div');
  host.dataset.bpRoot = '__picture';
  host.setAttribute('aria-hidden', 'true');
  Object.assign(host.style, { position: 'fixed', left: '-100000px', top: '0', width: `${frame.width}px`, height: `${frame.height}px`, pointerEvents: 'none' });
  for (const [k, v] of Object.entries({ ...tokenVariables(doc), ...viewportVariables(doc, frame.width) })) host.style.setProperty(k, v);
  document.body.appendChild(host);
  const root = createRoot(host);
  try {
    flushSync(() => root.render(<Tagged node={node} />));
    await document.fonts?.ready;
    const images = Array.from(host.querySelectorAll('img'));
    for (let i = 0; i < 100 && images.some((img) => !img.complete); i++) await wait(30);
    const el = host.querySelector<HTMLElement>(`[data-node-id="${CSS.escape(frame.id)}"]`);
    if (!el) throw new Error('프레임을 그리지 못했어요');
    const { json } = await frameToLottie(node, { fps: 10 }, el);
    const background = typeof frame.style?.background === 'string' && frame.style.background.startsWith('#') ? frame.style.background : '#ffffff';
    return await renderStill(json, { maxSize, background, type: 'image/png' });
  } finally {
    root.unmount();
    host.remove();
  }
}

/** Bytes as base64, for answers that travel as JSON. */
export function toBase64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
