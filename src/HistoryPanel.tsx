import { useEffect, useRef, useState } from 'react';
import type { CSSProperties } from 'react';
import type { DesignDoc } from './doc';
import { FrameShot } from './FrameShot';
import { renderFrame, toBase64 } from './frameRender';
import { history, KIND_LABEL, shortValue, summaryLine, versionDate } from './history';
import type { CompareReport, ImageDiffSummary, Version } from './history';
import { Icon } from './Icons';
import type { Store } from './useDesignDoc';

interface Props {
  doc: DesignDoc;
  store: Store;
  /** Opens with this version compared (scripted screenshots). */
  startWith?: string;
  /** With `startWith`: shows this frame's pictures before and after. */
  startFrame?: string;
  /** With `startWith`: compares with this version instead of the design now. */
  startTo?: string;
  /** With `startFrame`: shows the changed pixels too. */
  startDiff?: boolean;
  onReveal: (target: { nodeId: string; page?: string }) => void;
  onNotice: (text: string) => void;
  onClose: () => void;
}

/** Shows only the difference part of the core's side-by-side picture, as wide as the panel. */
function diffCrop(s: ImageDiffSummary): CSSProperties {
  const w = Math.max(s.sizeBefore[0], s.sizeAfter[0]);
  return { width: `${((3 * w + 64) / w) * 100}%`, marginLeft: `-${((2 * w + 48) / w) * 100}%`, marginTop: `-${(16 / w) * 100}%`, maxWidth: 'none' };
}

/** 기록: saved versions, what changed since one of them (layers and frame pictures), and going back to it. */
export function HistoryPanel({ store, startWith, startFrame, startTo, startDiff, onReveal, onNotice, onClose }: Props) {
  const [versions, setVersions] = useState<Version[] | null>(null);
  const [label, setLabel] = useState('');
  const [picked, setPicked] = useState<string | null>(null);
  const [report, setReport] = useState<CompareReport | null>(null);
  const [frame, setFrame] = useState<{ id: string; before: DesignDoc | null; after: DesignDoc | null } | null>(null);
  const [to, setTo] = useState(startTo ?? 'current');
  const [pixels, setPixels] = useState<{ png: string; summary: ImageDiffSummary } | null>(null);
  const pixelRef = useRef<HTMLElement>(null);
  // The picture of the changed pixels comes in below the fold of the panel; show it.
  useEffect(() => {
    if (pixels) pixelRef.current?.scrollIntoView({ block: 'center' });
  }, [pixels]);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');

  const run = async <T,>(what: string, fn: () => Promise<T>): Promise<T | undefined> => {
    setBusy(what);
    setError('');
    try {
      return await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy('');
    }
  };
  const refresh = () => run('불러오는 중', async () => setVersions(await history.list()));
  const compare = (id: string, target = to) =>
    run('비교하는 중', async () => {
      setPicked(id);
      setFrame(null);
      setPixels(null);
      // "current" is the design on disk, so what is on screen is saved first.
      await store.flush();
      setReport(await history.compare(id, target));
    });
  const sideOf = (version: string, id: string) => (version === 'current' ? Promise.resolve(store.get()) : history.frame(version, id).catch(() => null));

  useEffect(() => {
    void refresh().then(async () => {
      if (!startWith) return;
      await compare(startWith, startTo ?? 'current');
      if (!startFrame) return;
      const [before, after] = await Promise.all([sideOf(startWith, startFrame), sideOf(startTo ?? 'current', startFrame)]);
      setFrame({ id: startFrame, before, after });
      if (startDiff && before && after) await diffPixels(startFrame, before, after);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const save = () =>
    run('저장하는 중', async () => {
      await store.flush();
      await history.save(label.trim() || '이름 없는 버전');
      setLabel('');
      onNotice('버전을 저장했어요');
      await refresh();
    });
  const restore = (v: Version) =>
    run('되돌리는 중', async () => {
      if (!window.confirm(`'${v.label}' (${versionDate(v)}) 버전으로 되돌릴까요?\n지금 디자인은 '되돌리기 전' 버전으로 남고, ⌘Z로도 돌아올 수 있어요.`)) return;
      await store.flush();
      await history.save('되돌리기 전');
      store.commit(await history.read(v.id));
      onNotice(`'${v.label}' 버전으로 되돌렸어요`);
      setReport(null);
      setPicked(null);
      await refresh();
    });
  const remove = (v: Version) =>
    run('지우는 중', async () => {
      if (!window.confirm(`'${v.label}' (${versionDate(v)}) 버전을 지울까요?`)) return;
      await history.remove(v.id);
      if (picked === v.id) setReport(null);
      await refresh();
    });
  const showFrame = (id: string) =>
    run('그리는 중', async () => {
      setPixels(null);
      const [before, after] = picked ? await Promise.all([sideOf(picked, id), sideOf(to, id)]) : [null, null];
      setFrame({ id, before, after });
    });
  const diffPixels = (id: string, before: DesignDoc, after: DesignDoc) =>
    run('픽셀을 비교하는 중', async () => {
      const [a, b] = [await renderFrame(before, id, 600), await renderFrame(after, id, 600)];
      setPixels(await history.imageDiff(toBase64(a), toBase64(b)));
    });

  const current = versions?.find((v) => v.id === picked);
  const target = to === 'current' ? null : versions?.find((v) => v.id === to);
  const toLabel = target ? target.label : '지금';
  return (
    <div className="text-check history-panel" role="dialog" aria-label="기록">
      <header>
        <h3>기록</h3>
        <button className="icon-btn" aria-label="기록 닫기" onClick={onClose}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <div className="history-save">
        <input
          placeholder="버전 이름 (예: 시안 2 확정)"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && void save()}
        />
        <button className="primary" disabled={Boolean(busy)} onClick={() => void save()}>
          지금 버전 저장
        </button>
      </div>
      <p className="text-check-note">저장할 때 5분마다 자동 버전을 남겨요(최근 8개). 이름 붙인 버전은 지울 때까지 남아요.</p>
      {error && <p className="text-check-config-error">{error}</p>}
      {busy && <p className="text-check-note">{busy}…</p>}
      {versions && !versions.length && <p className="text-check-note">아직 버전이 없어요.</p>}
      <ul className="history-list">
        {versions?.map((v) => (
          <li key={v.id} className={picked === v.id ? 'active' : ''}>
            <button onClick={() => void compare(v.id)}>
              <span className="history-label">{v.label}</span>
              <span className={`check-chip ${v.automatic ? '' : 'named'}`}>{v.automatic ? '자동' : '이름'}</span>
              <span className="text-check-meta">
                {versionDate(v)} · {Math.max(1, Math.round(v.size / 1024))}KB
              </span>
            </button>
          </li>
        ))}
      </ul>
      {current && report && (
        <section className="check-preview history-compare" aria-label="비교">
          <h4>
            {current.label} → {toLabel}: {summaryLine(report)}
          </h4>
          <label className="history-to">
            <span>비교할 버전</span>
            <select
              value={to}
              aria-label="비교할 버전"
              onChange={(e) => {
                setTo(e.target.value);
                void compare(current.id, e.target.value);
              }}
            >
              <option value="current">지금 디자인</option>
              {versions
                ?.filter((v) => v.id !== current.id)
                .map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.label} · {versionDate(v)}
                  </option>
                ))}
            </select>
          </label>
          <div className="check-actions">
            <button className="primary" disabled={Boolean(busy)} onClick={() => void restore(current)}>
              이 버전으로 되돌리기
            </button>
            <button disabled={Boolean(busy)} onClick={() => void remove(current)}>
              버전 지우기
            </button>
          </div>
          {report.frames.length > 0 && (
            <div className="check-chips">
              {report.frames.map((f) => (
                <button key={f.id} className={`check-chip ${frame?.id === f.id ? 'active' : ''}`} onClick={() => void showFrame(f.id)}>
                  {f.name} {f.kind === 'changed' ? f.changes : KIND_LABEL[f.kind]}
                </button>
              ))}
            </div>
          )}
          {frame && (
            <div className="frame-compare">
              <figure>
                <figcaption>전 ({current.label})</figcaption>
                {frame.before ? <FrameShot doc={frame.before} frameId={frame.id} width={150} /> : null}
              </figure>
              <figure>
                <figcaption>{toLabel}</figcaption>
                {frame.after ? <FrameShot doc={frame.after} frameId={frame.id} width={150} /> : null}
              </figure>
            </div>
          )}
          {frame?.before && frame.after && !pixels && (
            <button className="wide-btn" disabled={Boolean(busy)} onClick={() => void diffPixels(frame.id, frame.before!, frame.after!)}>
              픽셀 차이 보기
            </button>
          )}
          {pixels && (
            <figure className="pixel-diff" ref={pixelRef}>
              <div className="pixel-diff-crop">
                {/* The core's picture is before | after | difference with 16px gaps; the pictures above show the first two. */}
                <img src={`data:image/png;base64,${pixels.png}`} alt="바뀐 픽셀(빨강)" style={diffCrop(pixels.summary)} />
              </div>
              <figcaption>
                바뀐 픽셀(빨강) {pixels.summary.changedPixels.toLocaleString('ko-KR')}개 ({(pixels.summary.changedRatio * 100).toFixed(2)}%)
              </figcaption>
            </figure>
          )}
          {report.document?.map((d, i) => (
            <p key={i} className="text-check-hint">
              {d.what === 'token' ? `토큰 ${d.id} ${KIND_LABEL[d.kind as 'added']}` : `${d.what} 바뀜`}
              {d.changes?.map((c) => ` · ${c.key}: ${shortValue(c.before)} → ${shortValue(c.after)}`).join('')}
            </p>
          ))}
          <ul className="text-check-list">
            {report.layers.map((l) => (
              <li key={`${l.kind}/${l.id}`}>
                <button disabled={l.kind === 'removed'} onClick={() => onReveal({ nodeId: l.id })}>
                  <span className="text-check-message">
                    <b className={`history-kind ${l.kind}`}>{KIND_LABEL[l.kind]}</b> {l.name}
                  </span>
                  {l.changes?.slice(0, 4).map((c) => (
                    <span key={c.key} className="text-check-meta">
                      {c.key}: {shortValue(c.before)} → {shortValue(c.after)}
                    </span>
                  ))}
                  {l.move && l.kind === 'moved' && (
                    <span className="text-check-meta">
                      {l.move.from.parent ?? '캔버스'} {l.move.from.index + 1}번째 → {l.move.to.parent ?? '캔버스'} {l.move.to.index + 1}번째
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
          {report.truncated ? <p className="text-check-note">외 {report.truncated}개</p> : null}
        </section>
      )}
    </div>
  );
}
