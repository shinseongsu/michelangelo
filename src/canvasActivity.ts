/**
 * Whether the canvas is being panned or zoomed right now. Media layers pause while it moves (and resume shortly
 * after), since redrawing playing Lottie scenes every frame is what made moving around media-heavy pages stutter.
 */
const listeners = new Set<(moving: boolean) => void>();
let moving = false;
let timer = 0;

/** Called on every viewport change; the canvas counts as still 300 ms after the last one. */
export function canvasMoved() {
  if (!moving) {
    moving = true;
    listeners.forEach((l) => l(true));
  }
  window.clearTimeout(timer);
  timer = window.setTimeout(() => {
    moving = false;
    listeners.forEach((l) => l(false));
  }, 300);
}

export function onCanvasMoving(listener: (moving: boolean) => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export const isCanvasMoving = () => moving;
