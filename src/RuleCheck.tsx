import { useCallback, useEffect, useRef, useState } from 'react';
import { CATEGORY_LABEL, KIND_LABEL, pageName, percent, RULE_LABEL, ruleCounts, showValue, summaryText, summaryTone } from './checks';
import type { CheckFinding, CheckKind, CheckReport, CoverageByCategory, FixResult, LargeTextItem } from './checks';
import type { DesignDoc } from './doc';
import { scaleCollection } from './textCheck';
import { modeLabel } from './tokens';
import { turnRuleOff } from './layerLint';
import { SiteCheck } from './SiteCheck';
import { transport } from './transport';

const STEP = 150;

interface Props {
  doc: DesignDoc;
  kind: CheckKind;
  currentPage: string;
  onReveal: (target: { nodeId: string; context?: string | null; page?: string }) => void;
  /** Commits a fixed document (undoable). */
  onApply: (doc: DesignDoc) => void;
  onUndo: () => void;
  largeText?: { items: LargeTextItem[] | null; onRun: () => void };
  /** After the first check: go to the first finding, preview the automatic fixes, or check the exported site. */
  startAction?: 'reveal' | 'preview' | 'site';
}

const SEVERITY: Record<string, string> = { error: '오류', warn: '경고', info: '참고' };

/** One kind of 점검 from the Rust core: the summary, kind-specific numbers, and findings that lead to their layer. */
export function RuleCheck({ doc, kind, currentPage, onReveal, onApply, onUndo, largeText, startAction }: Props) {
  const [result, setResult] = useState<{ doc: DesignDoc; report: CheckReport } | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState('');
  const [rule, setRule] = useState<string | null>(null);
  const [shown, setShown] = useState(STEP);
  const [preview, setPreview] = useState<{ doc: DesignDoc; fixed: FixResult } | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const run = useCallback(
    async (target: DesignDoc) => {
      setRunning(true);
      setError('');
      try {
        const reports = await transport.check(target, [kind]);
        const report = reports[kind];
        if (report) setResult({ doc: target, report });
      } catch (e) {
        setError(`점검하지 못했어요: ${String(e)}`);
      }
      setRunning(false);
    },
    [kind],
  );

  // Checks when the tab opens; later edits mark the result as old instead of checking a huge file on every change.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void run(doc), [run]);

  const apply = async (keys?: string[]) => {
    try {
      const fixed = await transport.fix(doc, [kind], keys);
      if (!keys) return setPreview({ doc, fixed });
      commit(fixed);
    } catch (e) {
      setError(`고치지 못했어요: ${String(e)}`);
    }
  };
  const turnOff = (f: CheckFinding) => {
    const next = turnRuleOff(doc, f.nodeId, f.rule);
    onApply(next);
    setDone(`'${f.nodeId.split('::')[0]}'에서 ${RULE_LABEL[f.rule] ?? f.rule} 규칙을 껐어요`);
    void run(next);
  };
  const commit = (fixed: FixResult) => {
    const count = fixed.applied.filter((a) => !a.skipped).length;
    onApply(fixed.doc);
    setPreview(null);
    setDone(`${count}개를 고쳤어요`);
    void run(fixed.doc);
  };

  const started = useRef(false);
  useEffect(() => {
    if (!result || !startAction || started.current) return;
    started.current = true;
    const first = result.report.findings[0];
    if (startAction === 'reveal' && first) onReveal({ nodeId: first.nodeId, context: first.context ?? null, page: first.page });
    if (startAction === 'preview') void apply();
    // Runs once, when the first report arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [result]);

  const report = result?.report;
  const stale = Boolean(result && result.doc !== doc);
  const findings = report ? report.findings.filter((f) => !rule || f.rule === rule) : [];

  return (
    <>
      <div className="text-check-actions check-actions">
        <button className="primary" disabled={running} onClick={() => void run(doc)}>
          {running ? '점검 중…' : stale ? '바뀐 디자인 다시 점검' : '다시 점검'}
        </button>
        {report && report.summary.fixable > 0 && !stale && (
          <button disabled={running} onClick={() => void apply()}>
            자동 수정 {report.summary.fixable}개 미리보기
          </button>
        )}
      </div>
      {error && <p className="text-check-config-error">{error}</p>}
      {done && (
        <p className="check-done" aria-live="polite">
          {done} ·{' '}
          <button
            className="link"
            onClick={() => {
              onUndo();
              setDone(null);
            }}
          >
            되돌리기
          </button>
        </p>
      )}
      {preview && (
        <section className="check-preview" aria-label="자동 수정 미리보기">
          <h4>바뀌는 값 {preview.fixed.applied.filter((a) => !a.skipped).length}개</h4>
          <ul>
            {preview.fixed.applied.slice(0, 80).map((a) => (
              <li key={a.key}>
                <code>{a.path}</code>
                <span>{a.skipped ? `건너뜀: ${a.skipped}` : `${showValue(a.before)} → ${showValue(a.after)}`}</span>
              </li>
            ))}
          </ul>
          {preview.fixed.applied.length > 80 && <p className="muted">외 {preview.fixed.applied.length - 80}개</p>}
          <div className="check-actions">
            <button className="primary" disabled={preview.doc !== doc} onClick={() => commit(preview.fixed)}>
              {preview.doc !== doc ? '디자인이 바뀌어 다시 미리보기가 필요해요' : '모두 적용'}
            </button>
            <button onClick={() => setPreview(null)}>취소</button>
          </div>
        </section>
      )}

      {report && (
        <>
          <p className={`text-check-summary ${summaryTone(report)}`} aria-live="polite">
            {summaryText(report)}
            <small>
              {KIND_LABEL[kind]} 점검{report.summary.fixable ? ` · 자동 수정 가능 ${report.summary.fixable}개` : ''}
              {report.ignoredByLayer ? ` · 레이어에서 끈 결과 ${report.ignoredByLayer}개` : ''}
              {stale ? ' · 디자인이 바뀌어 다시 점검이 필요해요' : ''}
            </small>
          </p>
          {report.configErrors?.map((e) => (
            <p key={e} className="text-check-config-error">
              {e}
            </p>
          ))}
          {kind === 'design' && report.coverage && <CoverageTable report={report} currentPage={currentPage} />}
          {kind === 'accessibility' && report.contrast && <ContrastSummary report={report} />}
          {kind === 'accessibility' && largeText && <LargeText {...largeText} scale={scaleNote(doc)} onReveal={onReveal} />}
          {kind === 'accessibility' && <SiteCheck doc={doc} onReveal={onReveal} autoRun={startAction === 'site'} />}
          {ruleCounts(report).length > 1 && (
            <div className="check-chips" role="group" aria-label="규칙으로 거르기">
              <button className={rule === null ? 'active' : ''} aria-pressed={rule === null} onClick={() => setRule(null)}>
                전체 {report.findings.length}
              </button>
              {ruleCounts(report).map(({ rule: r, count }) => (
                <button key={r} className={rule === r ? 'active' : ''} aria-pressed={rule === r} onClick={() => setRule(rule === r ? null : r)}>
                  {RULE_LABEL[r] ?? r} {count}
                </button>
              ))}
            </div>
          )}
          <ul className="text-check-list">
            {findings.slice(0, shown).map((f) => (
              <Item
                key={f.key}
                f={f}
                doc={doc}
                onReveal={onReveal}
                onFix={stale ? undefined : () => void apply([f.key])}
                onOff={stale ? undefined : () => turnOff(f)}
              />
            ))}
          </ul>
          {findings.length > shown && (
            <button className="check-more" onClick={() => setShown(shown + STEP)}>
              {findings.length - shown}개 더 보기
            </button>
          )}
          {report.notes?.map((n) => (
            <p key={n} className="text-check-note">
              {n}
            </p>
          ))}
        </>
      )}
    </>
  );
}

interface ItemProps {
  f: CheckFinding;
  doc: DesignDoc;
  onReveal: Props['onReveal'];
  onFix?: () => void;
  onOff?: () => void;
}

function Item({ f, doc, onReveal, onFix, onOff }: ItemProps) {
  return (
    <li className="check-item">
      <button onClick={() => onReveal({ nodeId: f.nodeId, context: f.context ?? null, page: f.page })}>
        <span className={`text-check-sev ${f.severity}`}>{SEVERITY[f.severity]}</span>
        <span className="text-check-message">{f.message}</span>
        <span className="text-check-meta">
          {[pageName(doc, f.page), RULE_LABEL[f.rule] ?? f.rule].filter(Boolean).join(' · ')} · <code>{f.path}</code>
        </span>
        {f.suggestion && f.rule !== 'dictionary' && f.rule !== 'ending' && <span className="text-check-hint">제안: {f.suggestion}</span>}
      </button>
      <div className="check-item-actions">
        {f.fix && onFix && (
          <button className="check-fix" onClick={onFix} title={f.fixable ? '보이는 모습은 그대로예요' : '보이는 모습이 바뀌어요'}>
            {f.fixable ? '고치기' : f.rule === 'component-detached' ? '인스턴스로' : '제안 적용'}
          </button>
        )}
        {onOff && (
          <button className="check-off" onClick={onOff} title={`이 ${f.nodeId.includes('::') ? '인스턴스' : '레이어'}와 그 안에서 이 규칙을 꺼요 (lint 설정)`}>
            끄기
          </button>
        )}
      </div>
    </li>
  );
}

function CoverageTable({ report, currentPage }: { report: CheckReport; currentPage: string }) {
  const page = report.coverage!.pages.find((p) => p.id === currentPage);
  const cats = Object.keys(CATEGORY_LABEL) as (keyof CoverageByCategory)[];
  return (
    <section className="check-coverage" aria-label="토큰 사용률">
      <table>
        <thead>
          <tr>
            <th>토큰 사용률</th>
            <th>문서</th>
            {page && <th>이 페이지</th>}
          </tr>
        </thead>
        <tbody>
          {cats.map((c) => (
            <tr key={c}>
              <td>{CATEGORY_LABEL[c]}</td>
              <td>
                {percent(report.coverage!.document[c])} <small>{report.coverage!.document[c].total}곳</small>
              </td>
              {page && <td>{percent(page.coverage[c])}</td>}
            </tr>
          ))}
        </tbody>
      </table>
      {report.candidates && (
        <div className="check-candidates">
          <b>토큰 후보</b> (토큰 없이 자주 쓴 값)
          {cats
            .filter((c) => report.candidates![c]?.length)
            .map((c) => (
              <p key={c}>
                {CATEGORY_LABEL[c]}:{' '}
                {report.candidates![c]!.map((v) => (
                  <span key={v.value} className="check-chip">
                    {c === 'color' && <i className="swatch" style={{ background: v.value }} />}
                    {v.value} ×{v.count}
                  </span>
                ))}
              </p>
            ))}
        </div>
      )}
    </section>
  );
}

function ContrastSummary({ report }: { report: CheckReport }) {
  const c = report.contrast!;
  return (
    <section className="check-contrast" aria-label="글자 대비">
      <p>
        글자 {c.checked}개의 대비를 계산했어요 ({c.themes.map((t) => t.split(' · ').map(modeLabel).join(' · ')).join(', ')} 테마).
        {c.unknown ? ` 배경을 알 수 없는 글자 ${c.unknown}개는 직접 봐 주세요.` : ''}
      </p>
      {c.failingPairs.slice(0, 5).map((p) => (
        <p key={`${p.text}/${p.background}`} className="check-pair">
          <span className="pair-sample" style={{ color: p.text, background: p.background }}>
            가
          </span>
          {p.text} / {p.background} · {p.ratio}:1 · {p.count}곳
        </p>
      ))}
    </section>
  );
}

/** How 문구 점검 enlarges text: the 글자 배율 collection's modes when the design has one. */
function scaleNote(doc: DesignDoc): string | undefined {
  const c = scaleCollection(doc);
  return c && `${c.name} 모드(${c.modes.map((m) => `${modeLabel(m)} ×${c.fontScale?.[m] ?? 1}`).join(' · ')})로`;
}

function LargeText({ items, scale, onRun, onReveal }: { items: LargeTextItem[] | null; scale?: string; onRun: () => void; onReveal: Props['onReveal'] }) {
  return (
    <section className="check-large" aria-label="큰 글씨">
      <h4>큰 글씨에서 깨지는 문구 (문구 점검)</h4>
      {items === null ? (
        <p>
          {scale ?? '글씨를 150%·200%로'} 키워 캔버스에서 직접 재요.{' '}
          <button className="link" onClick={onRun}>
            문구 점검 실행
          </button>
        </p>
      ) : items.length === 0 ? (
        <p>큰 글씨에서 깨지는 문구가 없어요.</p>
      ) : (
        <ul className="text-check-list">
          {items.slice(0, 30).map((i) => (
            <li key={i.key}>
              <button onClick={() => onReveal({ nodeId: i.id, context: i.context })}>
                <span className={`text-check-sev ${i.severity}`}>{i.severity === 'error' ? '오류' : '경고'}</span>
                <span className="text-check-message">{i.message}</span>
                <span className="text-check-meta">글씨 {Math.round(i.scale * 100)}%부터</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
