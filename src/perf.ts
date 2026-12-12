import { invoke } from '@tauri-apps/api/core';
import type { ProfilerOnRenderCallback } from 'react';
import { isDesktop } from './workspace';

/**
 * Measures the editor as it runs: frame times from requestAnimationFrame, React render time per area through
 * <Profiler>, and DOM size. The 성능 표시 HUD shows it live; the desktop app also appends it to perf.log in its
 * data folder, so a run can be read afterwards. `MICHELANGELO_BENCH=1` makes the app run a scripted benchmark.
 */

const FRAME_BUFFER = 600;
const frames: number[] = [];
let last = 0;
let loop = 0;
let listeners = 0;

interface RenderStat {
  count: number;
  total: number;
  max: number;
}
let renders = new Map<string, RenderStat>();

/** What happened during each frame, for explaining slow ones: DOM nodes added and React render time. */
interface FrameNote {
  dt: number;
  added: number;
  removed: number;
  reactMs: number;
  at: number;
}
const notes: FrameNote[] = [];
let addedNow = 0,
  removedNow = 0,
  reactNow = 0;
let mutations: MutationObserver | undefined;

export const onRender: ProfilerOnRenderCallback = (id, _phase, actualDuration) => {
  if (!listeners) return;
  if (id === 'app') reactNow += actualDuration;
  const s = renders.get(id) ?? { count: 0, total: 0, max: 0 };
  s.count += 1;
  s.total += actualDuration;
  s.max = Math.max(s.max, actualDuration);
  renders.set(id, s);
};

function tick(t: number) {
  if (last) {
    frames.push(t - last);
    if (frames.length > FRAME_BUFFER) frames.shift();
    notes.push({ dt: Math.round(t - last), added: addedNow, removed: removedNow, reactMs: Math.round(reactNow * 10) / 10, at: Math.round(t) });
    if (notes.length > FRAME_BUFFER) notes.shift();
  }
  addedNow = removedNow = reactNow = 0;
  last = t;
  loop = requestAnimationFrame(tick);
}

/** Starts measuring; the returned function stops when nobody else is measuring. */
export function startMeasuring() {
  if (listeners++ === 0) {
    frames.length = 0;
    renders = new Map();
    last = 0;
    loop = requestAnimationFrame(tick);
    mutations = new MutationObserver((list) => {
      for (const m of list) {
        addedNow += m.addedNodes.length;
        removedNow += m.removedNodes.length;
      }
    });
    mutations.observe(document.body, { childList: true, subtree: true });
  }
  return () => {
    if (--listeners === 0) {
      cancelAnimationFrame(loop);
      mutations?.disconnect();
    }
  };
}

export interface Snapshot {
  frames: number;
  fps: number;
  p50: number;
  p95: number;
  worst: number;
  /** Frames over 50 ms: the stutters people notice. */
  janky: number;
  renders: Record<string, { count: number; totalMs: number; maxMs: number }>;
  dom: { canvas: number; total: number };
  recent: number[];
  /** The slowest frames with what happened in them. */
  slowest: FrameNote[];
}

/** What happened since the last call (frame times and renders), and the DOM size now. */
export function takeSnapshot(): Snapshot {
  const list = frames.splice(0);
  const slowest = notes
    .splice(0)
    .filter((n) => n.dt > 50)
    .sort((a, b) => b.dt - a.dt)
    .slice(0, 8);
  const sorted = [...list].sort((a, b) => a - b);
  const at = (q: number) => (sorted.length ? Math.round(sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))] * 10) / 10 : 0);
  const total = list.reduce((a, b) => a + b, 0);
  const out: Snapshot['renders'] = {};
  for (const [id, s] of renders) out[id] = { count: s.count, totalMs: Math.round(s.total * 10) / 10, maxMs: Math.round(s.max * 10) / 10 };
  renders = new Map();
  return {
    frames: list.length,
    fps: total ? Math.round((list.length * 1000) / total) : 0,
    p50: at(0.5),
    p95: at(0.95),
    worst: at(1),
    janky: list.filter((d) => d > 50).length,
    renders: out,
    dom: { canvas: document.querySelector('.world')?.getElementsByTagName('*').length ?? 0, total: document.getElementsByTagName('*').length },
    recent: list.slice(-120),
    slowest,
  };
}

/** Appends a line to perf.log in the app's data folder (desktop only). */
export function logLine(entry: unknown) {
  if (!isDesktop()) return;
  void invoke('perf_log', { line: JSON.stringify({ at: new Date().toISOString(), ...(entry as object) }) }).catch(() => {});
}

export async function benchRequested(): Promise<boolean> {
  if (!isDesktop()) return new URLSearchParams(location.search).has('bench');
  return invoke<boolean>('perf_bench').catch(() => false);
}

let lastInputAt = 0;
for (const type of ['pointerdown', 'pointermove', 'wheel', 'keydown'] as const) {
  window.addEventListener(
    type,
    () => {
      lastInputAt = Date.now();
    },
    { capture: true, passive: true },
  );
}
/** When the person last touched the mouse, trackpad, or keyboard (ms since the epoch). */
export const lastInput = () => lastInputAt;

let benchActive = false;
export const benchRunning = () => benchActive;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const twoFrames = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

/**
 * Plays the gestures that felt slow on a few heavy pages: a trackpad pan (one wheel event per frame) and a pinch
 * zoom, measuring frames and renders for each. Results go to perf.log (and the console).
 */
export async function runBench(pageNames = ['플레이', '시나리오 · 대사', '캐릭터 · 이미지 모음', '스토리보드 · 고교 3학년']) {
  benchActive = true;
  const stop = startMeasuring();
  const report = (entry: object) => {
    console.log('[bench]', JSON.stringify(entry));
    logLine({ bench: true, ...entry });
  };
  try {
    for (let i = 0; i < 300 && !document.querySelector('.page-row'); i++) await sleep(100);
    await sleep(3000);
    report({ step: 'start', ua: navigator.userAgent, size: [innerWidth, innerHeight], dpr: devicePixelRatio });
    const stage = document.querySelector<HTMLElement>('.stage')!;
    const box = stage.getBoundingClientRect();
    const wheel = (init: WheelEventInit) =>
      stage.dispatchEvent(
        new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, ...init }),
      );
    for (const name of pageNames) {
      const row = [...document.querySelectorAll<HTMLElement>('.page-row')].find((r) => r.textContent?.includes(name));
      if (!row) continue;
      takeSnapshot();
      const t = performance.now();
      row.click();
      await twoFrames();
      const switchMs = Math.round(performance.now() - t);
      const opened = takeSnapshot();
      await sleep(1500);
      takeSnapshot();
      // Pan: down, then right, then back, one event per frame like a trackpad.
      for (let k = 0; k < 120; k++) {
        wheel(k < 40 ? { deltaY: 14 } : k < 80 ? { deltaX: 14 } : { deltaY: -14, deltaX: -14 });
        await new Promise((r) => requestAnimationFrame(r));
      }
      await twoFrames();
      const pan = takeSnapshot();
      // Pinch zoom in and back out.
      for (let k = 0; k < 120; k++) {
        wheel({ deltaY: k < 60 ? -4 : 4, ctrlKey: true });
        await new Promise((r) => requestAnimationFrame(r));
      }
      await twoFrames();
      const zoom = takeSnapshot();
      const strip = ({ recent: _r, ...s }: Snapshot) => s;
      report({ step: 'page', page: name, switchMs, switchRenders: opened.renders, pan: strip(pan), zoom: strip(zoom) });
    }
    report({ step: 'done' });
  } finally {
    benchActive = false;
    stop();
  }
}
