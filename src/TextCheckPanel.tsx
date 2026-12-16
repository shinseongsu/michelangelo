import { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { Viewport } from './Canvas';
import type { DesignDoc } from './doc';
import { findNode, findPath } from './doc';
import { Icon } from './Icons';
import { isComposite, resolveView } from './resolve';
import { describeStress, displayName, lintTexts, measureTexts, modeStress, readLintConfig, ruleIds, rulesFor, textRules, scaleCollection } from './textCheck';
import { modeLabel } from './tokens';
import type { RuleId, RuleSetting, Severity, StressOptions, TextLintConfig, TextProblem } from './textCheck';
import './textCheck.css';

const FONT_SCALES = [1, 1.5, 2];
const LENGTH_SCALES = [1, 1.5, 2];
const SEVERITY_LABEL: Record<Severity, string> = { off: '끔', warn: '경고', error: '오류' };
const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));

interface Props {
  /** The saved design: names, real copy, rules, and the list of breakpoints come from here. */
  doc: DesignDoc;
  viewport: Viewport;
  /** What the canvas currently renders; the app draws `stressDoc(doc, stress)`. */
  stress: StressOptions;
  setStress: (stress: StressOptions) => void;
  selectedId: string | null;
  onSelect: (id: string, context: string | null) => void;
  onSaveConfig: (config: TextLintConfig) => void;
  /** Sets (or with undefined clears) one rule's number on one layer. */
  onSetLayerRule: (id: string, rule: RuleId, value: number | undefined) => void;
  /** The last full check, kept by the 점검 panel so the accessibility tab can show its large-text results. */
  full: TextCheckResult | null;
  setFull: (full: TextCheckResult | null) => void;
  /** Starts a full check as soon as the tab opens. */
  autoRun?: boolean;
}

export interface TextCheckResult {
  doc: DesignDoc;
  findings: Finding[];
}

export interface Finding extends TextProblem {
  /** How many of the checked conditions show this problem. */
  conditions: number;
}

/** Keeps one entry per layer, frame, and rule: the mildest condition where it first breaks. */
function group(problems: TextProblem[]): Finding[] {
  const byKey = new Map<string, Finding>();
  for (const p of problems) {
    const key = `${p.context ?? ''}/${p.id}/${p.rule}`;
    const seen = byKey.get(key);
    if (seen) seen.conditions += 1;
    else byKey.set(key, { ...p, key, conditions: 1 });
  }
  return [...byKey.values()].sort((a, b) => (a.severity === b.severity ? 0 : a.severity === 'error' ? -1 : 1));
}

export function TextCheckPanel({ doc, viewport, stress, setStress, selectedId, onSelect, onSaveConfig, onSetLayerRule, full, setFull, autoRun }: Props) {
  const [live, setLive] = useState<TextProblem[]>([]);
  const [running, setRunning] = useState<string | null>(null);
  const [showRules, setShowRules] = useState(false);
  const [stage, setStage] = useState<HTMLElement | null>(null);
  const runningRef = useRef(false);
  const view = useMemo(() => resolveView(doc, null), [doc]);
  const { config, errors: configErrors } = useMemo(() => readLintConfig(doc), [doc]);
  const scale = useMemo(() => scaleCollection(doc), [doc]);

  useEffect(() => setStage(document.querySelector<HTMLElement>('.stage')), []);

  const ctx = useMemo(
    () => ({
      config,
      layer: (id: string) => findNode(view, id),
      frameName: (id: string) => displayName(findNode(view, id), id),
    }),
    [config, view],
  );

  const measure = (at: StressOptions) => {
    const world = document.querySelector<HTMLElement>('.stage .world');
    if (!world) return [];
    return lintTexts(
      measureTexts(world, (id) => findNode(view, id)?.type === 'text'),
      at,
      ctx,
    );
  };

  // Live check of what is on screen, after the stressed design has rendered and its fonts have loaded.
  useEffect(() => {
    if (runningRef.current) return;
    let cancelled = false;
    const run = () => !cancelled && !runningRef.current && setLive(measure(stress));
    void nextFrame().then(run);
    void document.fonts.ready.then(() => nextFrame()).then(run);
    return () => {
      cancelled = true;
    };
    // `measure` reads only `view` and `ctx`, which are listed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, stress, viewport, ctx]);

  /** Renders every configured condition in turn and collects what breaks, like running a linter. */
  const runAll = async () => {
    runningRef.current = true;
    const before = stress;
    const found: TextProblem[] = [];
    // With a 글자 배율 collection the check renders each of its modes (its tokens and scale) instead of plain percentages.
    const combos = scale
      ? scale.modes.flatMap((m) => config.lengthScales.map((lengthScale) => modeStress(scale, m, lengthScale)))
      : config.fontScales.flatMap((fontScale) => config.lengthScales.map((lengthScale) => ({ fontScale, lengthScale })));
    for (const [i, combo] of combos.entries()) {
      setRunning(`${i + 1}/${combos.length} · ${describeStress(combo)}`);
      setStress(combo);
      await nextFrame();
      await document.fonts.ready;
      await nextFrame();
      found.push(...measure(combo));
    }
    setStress(before);
    setFull({ doc, findings: group(found) });
    runningRef.current = false;
    setRunning(null);
  };

  // Opened from the accessibility tab's "문구 점검 실행": run the full check once.
  const autoRan = useRef(false);
  useEffect(() => {
    if (!autoRun || autoRan.current) return;
    autoRan.current = true;
    void nextFrame().then(() => runAll());
    // `runAll` is recreated each render; this runs once when the tab opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoRun]);

  const comboCount = config.fontScales.length * config.lengthScales.length;
  const findings = full && full.doc === doc ? full.findings : group(live);
  const stale = Boolean(full && full.doc !== doc);
  const errors = findings.filter((f) => f.severity === 'error').length;
  const warnings = findings.length - errors;

  const contextName = (context: string | null, id: string) => {
    if (context) {
      for (const page of doc.nodes) {
        const bp = page.breakpoints?.find((b) => b.id === context);
        if (bp) return `${page.name ?? page.id} · ${bp.name}`;
      }
      return '변형';
    }
    const page = findPath(view, id)?.[0];
    return page?.name ?? page?.id ?? '';
  };

  const setRule = (id: RuleId, setting: RuleSetting) => onSaveConfig({ ...config, rules: { ...config.rules, [id]: setting } });
  const toggleScale = (key: 'fontScales' | 'lengthScales', value: number) => {
    const list = config[key].includes(value) ? config[key].filter((v) => v !== value) : [...config[key], value].sort();
    if (list.length) onSaveConfig({ ...config, [key]: list });
  };

  const selected = selectedId ? findNode(view, selectedId) : undefined;
  const selectedRules = selected?.type === 'text' && !isComposite(selected.id) ? rulesFor(selected, config) : null;
  const layerLint = (selected as { lint?: Record<string, unknown> } | undefined)?.lint ?? {};
  const box = stage?.getBoundingClientRect();

  return (
    <>
      <div className="text-check-actions">
        <button className="primary" disabled={Boolean(running)} onClick={() => void runAll()}>
          {running ? `점검 중 ${running}` : `전체 점검 (${(scale ? scale.modes.length : config.fontScales.length) * config.lengthScales.length}개 조건)`}
        </button>
      </div>
      <div className="text-check-row">
        <span>화면에서 보기</span>
        {scale ? (
          <div className="segmented" role="group" aria-label={`${scale.name} 모드`}>
            {scale.modes.map((m) => {
              const on = (stress.textMode ?? scale.modes[0]) === m;
              return (
                <button
                  key={m}
                  className={on ? 'active' : ''}
                  aria-pressed={on}
                  disabled={Boolean(running)}
                  title={`${scale.name} ${modeLabel(m)} 모드: 토큰은 그 모드 값, px로 쓴 글자는 ×${scale.fontScale?.[m] ?? 1}`}
                  onClick={() => setStress(modeStress(scale, m, stress.lengthScale))}
                >
                  {modeLabel(m)}
                </button>
              );
            })}
          </div>
        ) : (
          <div className="segmented" role="group" aria-label="글씨 크기">
            {FONT_SCALES.map((v) => (
              <button
                key={v}
                className={stress.fontScale === v ? 'active' : ''}
                aria-pressed={stress.fontScale === v}
                disabled={Boolean(running)}
                onClick={() => setStress({ ...stress, fontScale: v })}
              >
                {v * 100}%
              </button>
            ))}
          </div>
        )}
        <div className="segmented" role="group" aria-label="문구 길이">
          {LENGTH_SCALES.map((v) => (
            <button
              key={v}
              className={stress.lengthScale === v ? 'active' : ''}
              aria-pressed={stress.lengthScale === v}
              disabled={Boolean(running)}
              onClick={() => setStress({ ...stress, lengthScale: v })}
            >
              {v === 1 ? '원문' : `${v}배`}
            </button>
          ))}
        </div>
      </div>

      <p className={`text-check-summary ${errors ? 'bad' : warnings ? 'warn' : 'good'}`} aria-live="polite">
        {findings.length ? `오류 ${errors}개 · 경고 ${warnings}개` : '규칙을 어긴 문구가 없습니다'}
        <small>
          {full && !stale ? '전체 점검 결과' : `지금 화면 (${describeStress(stress)})`}
          {stale ? ' · 디자인이 바뀌어 다시 점검이 필요해요' : ''}
        </small>
      </p>
      {configErrors.map((e) => (
        <p key={e} className="text-check-config-error">
          {e}
        </p>
      ))}

      <ul className="text-check-list">
        {findings.map((f) => (
          <li key={f.key}>
            <button onClick={() => onSelect(f.id, f.context)}>
              <span className={`text-check-sev ${f.severity}`}>{f.severity === 'error' ? '오류' : '경고'}</span>
              <span className="text-check-message">{f.message}</span>
              <span className="text-check-meta">
                {contextName(f.context, f.id)} ·{' '}
                {f.conditions > 1 && f.conditions === comboCount
                  ? `모든 조건(${comboCount}개)에서`
                  : `${describeStress(f.stress)}${f.conditions > 1 ? `부터 (${f.conditions}개 조건)` : ''}`}{' '}
                · <code>{f.rule}</code>
              </span>
              <span className="text-check-hint">{f.hint}</span>
            </button>
          </li>
        ))}
      </ul>

      {selectedRules && selected && (
        <section className="text-check-layer-rules">
          <h4>'{displayName(selected, selected.id)}' 레이어 규칙</h4>
          {(['max-lines', 'max-length'] as const).map((rule) => (
            <label key={rule} className="text-check-row">
              <span>{textRules()[rule].label}</span>
              <input
                type="number"
                min={rule === 'max-lines' ? 1 : 1}
                placeholder={selectedRules[rule].severity === 'off' ? '문서 규칙: 끔' : `문서 규칙: ${selectedRules[rule].value}`}
                value={typeof layerLint[rule] === 'number' ? String(layerLint[rule]) : ''}
                onChange={(e) => onSetLayerRule(selected.id, rule, e.target.value === '' ? undefined : Math.max(1, Number(e.target.value)))}
                aria-label={`이 레이어 ${textRules()[rule].label}`}
              />
              <span className="muted">{textRules()[rule].unit}</span>
            </label>
          ))}
        </section>
      )}

      <button className="text-check-rules-toggle" aria-expanded={showRules} onClick={() => setShowRules(!showRules)}>
        <Icon name="caret" size={10} /> 규칙 설정 (문서 전체)
      </button>
      {showRules && (
        <section className="text-check-rules">
          {ruleIds().map((id) => {
            const setting = config.rules[id] ?? 'off';
            const [severity, value] = Array.isArray(setting) ? setting : [setting, textRules()[id].defaultValue];
            return (
              <div key={id} className="text-check-rule">
                <div>
                  <b>{textRules()[id].label}</b> <code>{id}</code>
                  <p>{textRules()[id].description}</p>
                </div>
                <div className="segmented" role="group" aria-label={`${textRules()[id].label} 단계`}>
                  {(['off', 'warn', 'error'] as Severity[]).map((s) => (
                    <button
                      key={s}
                      className={severity === s ? 'active' : ''}
                      aria-pressed={severity === s}
                      onClick={() => setRule(id, textRules()[id].unit ? [s, value ?? textRules()[id].defaultValue ?? 1] : s)}
                    >
                      {SEVERITY_LABEL[s]}
                    </button>
                  ))}
                </div>
                {textRules()[id].unit && (
                  <label className="text-check-value">
                    <input
                      type="number"
                      min={1}
                      value={value ?? ''}
                      aria-label={`${textRules()[id].label} 값`}
                      onChange={(e) => setRule(id, [severity, Math.max(1, Number(e.target.value) || 1)])}
                    />
                    {textRules()[id].unit}
                  </label>
                )}
              </div>
            );
          })}
          <div className="text-check-rule">
            <div>
              <b>점검 조건</b>
              <p>전체 점검에서 확인할 글씨 크기와 문구 길이입니다</p>
            </div>
            <div className="segmented" role="group" aria-label="점검할 글씨 크기">
              {FONT_SCALES.map((v) => (
                <button
                  key={v}
                  className={config.fontScales.includes(v) ? 'active' : ''}
                  aria-pressed={config.fontScales.includes(v)}
                  onClick={() => toggleScale('fontScales', v)}
                >
                  {v * 100}%
                </button>
              ))}
            </div>
            <div className="segmented" role="group" aria-label="점검할 문구 길이">
              {LENGTH_SCALES.map((v) => (
                <button
                  key={v}
                  className={config.lengthScales.includes(v) ? 'active' : ''}
                  aria-pressed={config.lengthScales.includes(v)}
                  onClick={() => toggleScale('lengthScales', v)}
                >
                  {v === 1 ? '원문' : `${v}배`}
                </button>
              ))}
            </div>
          </div>
        </section>
      )}
      <p className="text-check-note">점검 중에는 캔버스를 편집할 수 없어요. 키운 글씨와 늘린 문구는 저장되지 않아요.</p>

      {stage &&
        box &&
        createPortal(
          <div className="text-check-layer">
            {!running &&
              live.map((p) => (
                <button
                  key={p.key}
                  className={`text-check-box ${p.severity}`}
                  title={p.message}
                  aria-label={p.message}
                  style={{ left: p.rect.left - box.left, top: p.rect.top - box.top, width: p.rect.width, height: p.rect.height }}
                  onClick={() => onSelect(p.id, p.context)}
                />
              ))}
          </div>,
          stage,
        )}
    </>
  );
}
