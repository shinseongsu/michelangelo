import { canvasPages, nodesOnPage } from './doc';
import type { DesignDoc, DesignNode } from './doc';
import { nodeElement } from './dom';
import { frameToLottie } from './lottie';
import { renderStill } from './motionRender';

/**
 * The start screen's picture of a design: its cover frame (the first frame on the first canvas page, as a
 * PowerPoint file shows its first slide), drawn from the canvas as the editor shows it.
 */

/** The first frame drawn on the first canvas page that is a page of the site (not a component or overlay). */
export function coverFrame(doc: DesignDoc, view: DesignNode[]): DesignNode | undefined {
  const first = canvasPages(doc)[0];
  if (!first) return;
  const ids = new Set(nodesOnPage(doc, first.id).map((n) => n.id));
  return view.find((n) => ids.has(n.id) && n.type === 'frame' && !n.hidden && !n.component && !n.overlay);
}

/** Draws `frame` from the canvas as a JPEG. `undefined` when it is not fully drawn there (another page, or culled). */
export async function captureFrame(frame: DesignNode): Promise<Uint8Array | undefined> {
  const el = nodeElement(document, frame.id, null);
  if (!el || el.hasAttribute('data-culled') || !el.offsetParent) return;
  const { json } = await frameToLottie(frame, { fps: 10 });
  const background = typeof frame.style?.background === 'string' && frame.style.background.startsWith('#') ? frame.style.background : '#ffffff';
  return renderStill(json, { maxSize: 720, background });
}
