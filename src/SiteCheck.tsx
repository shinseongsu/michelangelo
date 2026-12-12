import { useEffect, useRef, useState } from 'react';
import type { DesignDoc } from './doc';
import { checkSite } from './siteRun';
import { impactLabel } from './siteReport';
import type { SiteReport } from './siteReport';

interface Props {
  doc: DesignDoc;
  onReveal: (target: { nodeId: string; page?: string }) => void;
  /** Checks once right away (scripted screenshots). */
  autoRun?: boolean;
}

/** 접근성 tab: the exported site checked by axe-core in this window, each problem leading to its layer. */
export function SiteCheck({ doc, onReveal, autoRun }: Props) {
  const [result, setResult] = useState<{ doc: DesignDoc; report: SiteReport } | null>(null);
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [open, setOpen] = useState<string | null>(null);

  const run = async () => {
    setRunning('준비 중');
    setError('');
    try {
      setResult({ doc, report: await checkSite(doc, null, (p) => setRunning(p)) });
    } catch (e) {
      setError(`사이트를 점검하지 못했어요: ${String(e)}`);
    }
    setRunning(null);
  };

  const started = useRef(false);
  useEffect(() => {
    if (!autoRun || started.current) return;
    started.current = true;
    void run();
    // Once, when asked to.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoRun]);

  const report = result?.report;
  return (
    <section className="check-site" aria-label="내보낸 사이트 점검">
      <h4>내보낸 사이트 점검</h4>
      <p className="text-check-note">내보낸 HTML을 이 창 안에서 페이지마다 열고 axe-core로 WCAG 2.2 AA 규칙을 돌려요. 움직임은 멈춘 상태로 봐요.</p>
      <div className="check-actions">
        <button disabled={Boolean(running)} onClick={() => void run()}>
          {running ? `점검 중… ${running}` : result && result.doc !== doc ? '바뀐 디자인으로 다시 점검' : report ? '다시 점검' : '사이트 점검'}
        </button>
      </div>
      {error && <p className="text-check-config-error">{error}</p>}
      {report && (
        <>
          <p className={`text-check-summary ${report.summary.violations ? 'bad' : 'good'}`}>
            {report.summary.violations ? `규칙 ${report.summary.violations}개 · 요소 ${report.summary.elements}곳` : '찾은 문제가 없어요'}
            <small>
              axe-core {report.version} · 페이지 {report.pages.length}개{report.summary.incomplete ? ` · 직접 볼 것 ${report.summary.incomplete}곳` : ''}
            </small>
          </p>
          <ul className="text-check-list">
            {report.violations.map((v) => (
              <li key={v.rule} className="site-rule">
                <button onClick={() => setOpen(open === v.rule ? null : v.rule)} aria-expanded={open === v.rule}>
                  <span className={`text-check-sev ${v.impact === 'critical' || v.impact === 'serious' ? 'error' : 'warn'}`}>{impactLabel(v.impact)}</span>
                  <span className="text-check-message">{v.help}</span>
                  <span className="text-check-meta">
                    {v.rule} · {v.nodes.length}곳
                  </span>
                </button>
                {open === v.rule && (
                  <ul className="site-nodes">
                    {v.nodes.slice(0, 40).map((n, i) => (
                      <li key={i}>
                        <button onClick={() => onReveal({ nodeId: n.nodeId, page: undefined })}>
                          <code>{n.nodeId}</code> <span className="text-check-meta">{n.summary.split('\n').slice(1).join(' ')}</span>
                        </button>
                      </li>
                    ))}
                    {v.nodes.length > 40 && <li className="text-check-note">외 {v.nodes.length - 40}곳</li>}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
