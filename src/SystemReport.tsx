import { useEffect, useState } from 'react';
import type { DesignDoc } from './doc';
import type { SystemReport } from './library';
import { transport } from './transport';

const KINDS: { id: 'design' | 'accessibility' | 'writing'; label: string }[] = [
  { id: 'design', label: '디자인' },
  { id: 'accessibility', label: '접근성' },
  { id: 'writing', label: '문체' },
];

interface Props {
  doc: DesignDoc;
  onReveal: (target: { nodeId: string; page?: string }) => void;
  onOpenCheck?: (kind: 'design' | 'accessibility' | 'writing') => void;
}

/** 현황 tab: the design system in one place, the same report as MCP `report_design_system`. */
export function SystemReportView({ doc, onReveal }: Props) {
  const [result, setResult] = useState<{ doc: DesignDoc; report: SystemReport } | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const run = async () => {
    setBusy(true);
    setError('');
    try {
      setResult({ doc, report: await transport.library<SystemReport>(doc, 'report') });
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  // Runs once when the tab opens; later edits offer a fresh report instead of running on every change.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void run(), []);

  const r = result?.report;
  const rate = r?.coverage.rate;
  return (
    <>
      {busy && <p className="text-check-note">모든 점검을 돌리는 중…</p>}
      {error && <p className="text-check-config-error">{error}</p>}
      {result && result.doc !== doc && !busy && (
        <button className="link" onClick={() => void run()}>
          바뀐 디자인으로 다시 보기
        </button>
      )}
      {r && (
        <>
          <section className="report-grid" aria-label="디자인 시스템 현황">
            <div>
              <b>{rate === null || rate === undefined ? '—' : `${Math.round(rate * 100)}%`}</b>
              <span>토큰 사용률</span>
              <small>
                {r.coverage.tokens}/{r.coverage.total}곳
              </small>
            </div>
            <div>
              <b>{r.tokens.total}</b>
              <span>토큰</span>
              <small>안 쓰는 것 {r.tokens.unused.length}</small>
            </div>
            <div>
              <b>{r.components.total}</b>
              <span>컴포넌트</span>
              <small>
                안 쓰는 것 {r.components.unused.length} · 변형 {r.components.variants.unused.length}/{r.components.variants.total}
              </small>
            </div>
            <div>
              <b>{r.components.detached.count}</b>
              <span>떨어져 나온 레이어</span>
              <small>인스턴스가 아닌 복사본</small>
            </div>
          </section>
          <section className="check-preview" aria-label="점검 결과 수">
            <h4>점검</h4>
            {KINDS.map((k) => (
              <p key={k.id}>
                {k.label}: 오류 {r.checks[k.id].errors} · 경고 {r.checks[k.id].warnings} · 참고 {r.checks[k.id].info}
              </p>
            ))}
            <p className="text-check-meta">
              메모 열림 {r.notes.open} · 닫힘 {r.notes.resolved}
            </p>
          </section>
          {r.components.detached.count > 0 && (
            <section className="check-preview" aria-label="떨어져 나온 레이어">
              <h4>떨어져 나온 레이어 {r.components.detached.count}개</h4>
              <ul className="text-check-list">
                {r.components.detached.layers.map((l) => (
                  <li key={l.nodeId}>
                    <button onClick={() => onReveal({ nodeId: l.nodeId, page: l.page })}>
                      <span className="text-check-message">{l.nodeId}</span>
                      <span className="text-check-meta">{l.component} 컴포넌트와 같은 모양 · 점검 패널 디자인 탭에서 인스턴스로 되돌려요</span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
      )}
    </>
  );
}
