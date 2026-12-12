import { useEffect, useRef, useState } from 'react';
import { logLine, startMeasuring, takeSnapshot } from './perf';
import type { Snapshot } from './perf';

const AREAS: Record<string, string> = { canvas: '캔버스', layers: '레이어 패널', design: '디자인 패널', app: '전체 화면' };

/** 성능 표시: live frame times and render cost while you work, also written to perf.log every 2 s. */
export function PerfHud({ onClose }: { onClose: () => void }) {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const graph = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const stop = startMeasuring();
    let ticks = 0;
    const timer = window.setInterval(() => {
      const s = takeSnapshot();
      setSnap(s);
      // Only moments with activity are logged, so the file stays readable.
      if (++ticks % 2 === 0 && (s.janky || Object.keys(s.renders).length)) {
        const { recent: _r, ...rest } = s;
        logLine({ hud: true, ...rest });
      }
    }, 1000);
    return () => {
      window.clearInterval(timer);
      stop();
    };
  }, []);

  useEffect(() => {
    const c = graph.current;
    if (!c || !snap) return;
    const ctx = c.getContext('2d')!;
    const w = c.width,
      h = c.height;
    ctx.clearRect(0, 0, w, h);
    const bar = w / 120;
    snap.recent.forEach((ms, i) => {
      const height = Math.min(h, (ms / 100) * h);
      ctx.fillStyle = ms > 50 ? '#ff5b5b' : ms > 20 ? '#ffc53d' : '#3ddc84';
      ctx.fillRect(i * bar, h - height, Math.max(1, bar - 0.5), height);
    });
    ctx.fillStyle = '#ffffff40';
    ctx.fillRect(0, h - (16.7 / 100) * h, w, 1);
  }, [snap]);

  return (
    <div className="perf-hud" role="status" aria-label="성능 표시">
      <div className="perf-head">
        <strong>{snap ? `${snap.fps} fps` : '측정 중…'}</strong>
        {snap && (
          <span className={snap.janky ? 'bad' : ''}>
            가장 느린 프레임 {snap.worst}ms · 끊김 {snap.janky}회
          </span>
        )}
        <button aria-label="성능 표시 닫기" onClick={onClose}>
          ×
        </button>
      </div>
      <canvas ref={graph} width={240} height={40} className="perf-graph" />
      {snap && (
        <table>
          <tbody>
            {Object.entries(AREAS).map(([id, label]) => {
              const r = snap.renders[id];
              return (
                <tr key={id}>
                  <td>{label}</td>
                  <td>{r ? `${r.count}회` : '-'}</td>
                  <td>{r ? `합 ${r.totalMs}ms` : ''}</td>
                  <td className={r && r.maxMs > 16 ? 'bad' : ''}>{r ? `최대 ${r.maxMs}ms` : ''}</td>
                </tr>
              );
            })}
            <tr>
              <td>DOM</td>
              <td colSpan={3}>
                캔버스 {snap.dom.canvas.toLocaleString()} · 전체 {snap.dom.total.toLocaleString()}
              </td>
            </tr>
          </tbody>
        </table>
      )}
      <div className="perf-foot">1초마다 갱신 · 기록은 perf.log에 남아요 (⌥⌘P로 끄기)</div>
    </div>
  );
}
