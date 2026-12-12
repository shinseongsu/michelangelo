import type { DesignNode } from './doc';
import { stackCss } from './layout';
import { isMedia } from './media';

/**
 * Layer CSS for the canvas and thumbnails. The exported site and the preview are made by the Rust core
 * (`michelangelo-core`, src-tauri/core/src/css.rs and export.rs), which follows the same rules; the canvas
 * keeps this copy because it draws every frame synchronously while you edit.
 */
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

/** Top-level frames that are site pages; main components, overlays, and generated frames live on the canvas but are not pages. */
export const sitePages = (nodes: DesignNode[]) => nodes.filter((n) => n.type === 'frame' && !n.hidden && !n.component && !n.overlay && !n.generated);
export const overlayFrames = (nodes: DesignNode[]) => nodes.filter((n) => n.type === 'frame' && !n.component && Boolean(n.overlay));
