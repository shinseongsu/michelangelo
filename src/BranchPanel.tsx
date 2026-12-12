import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { DesignDoc, ReviewRequest } from './doc';
import { versionDate } from './history';
import { Icon } from './Icons';
import { transport } from './transport';
import type { Store } from './useDesignDoc';

/**
 * 브랜치·검토: design branches (as in Figma: try changes on a copy, then merge them back into main, choosing main or
 * the branch for each conflict) and review requests with every approval kept with who and when. The Rust side keeps
 * the branch files (design/.branches) and merges; review requests live in the design's `reviews`.
 */

interface Branch {
  id: string;
  name: string;
  createdAt: string;
  createdBy?: string;
  status: 'active' | 'merged' | 'archived';
  mergedAt?: string;
  mergedBy?: string;
}

interface Conflict {
  key: string;
  name: string;
  /** What main and the branch each changed in it since the branch started. */
  main: string[];
  branch: string[];
  resolved: boolean;
}

const NAME_KEY = 'michelangelo.noteAuthor';
const readName = () => {
  try {
    return localStorage.getItem(NAME_KEY) ?? '';
  } catch {
    return '';
  }
};

const STATUS: Record<string, string> = {
  active: '진행 중',
  merged: '병합됨',
  archived: '보관',
  open: '검토 중',
  approved: '승인됨',
  changes: '수정 요청',
  closed: '닫힘',
};
const DECISION: Record<string, string> = { approve: '승인', changes: '수정 요청', requested: '다시 요청', closed: '닫음' };
const KIND: Record<string, string> = { layer: '레이어', token: '토큰', collection: '컬렉션', page: '페이지', note: '메모', review: '검토', field: '설정' };
const when = (iso: string) => versionDate({ date: /^\d+$/.test(iso) ? iso : String(Date.parse(iso)) });

interface Props {
  doc: DesignDoc;
  store: Store;
  selectedFrame: string | null;
  /** Starts merging this branch (scripted screenshots of the conflict choice). */
  startMerge?: string;
  onNotice: (text: string) => void;
  onClose: () => void;
}

export function BranchPanel({ doc, store, selectedFrame, startMerge, onNotice, onClose }: Props) {
  const [state, setState] = useState<{ current: string; branches: Branch[] } | null>(null);
  const [name, setName] = useState(readName);
  const [draft, setDraft] = useState('');
  const [merging, setMerging] = useState<{ id: string; conflicts: Conflict[]; picks: Record<string, 'main' | 'branch'>; update: boolean } | null>(null);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [ask, setAsk] = useState({ reviewers: '', message: '' });
  const [comment, setComment] = useState<Record<string, string>>({});

  const run = async (what: string, fn: () => Promise<void>) => {
    setBusy(what);
    setError('');
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy('');
    }
  };
  const refresh = () => run('불러오는 중', async () => setState(await invoke('branch_state')));
  useEffect(() => {
    void refresh().then(() => (startMerge ? merge(startMerge, false) : undefined));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const keepName = (v: string) => {
    setName(v);
    try {
      localStorage.setItem(NAME_KEY, v);
    } catch {
      /* the name is only a convenience */
    }
  };
  const who = name.trim() || '디자이너';
  const current = state?.branches.find((b) => b.id === state.current);

  const create = () =>
    run('만드는 중', async () => {
      await store.flush();
      await invoke('branch_create', { name: draft.trim() || '새 브랜치', by: who });
      setDraft('');
      onNotice('브랜치를 만들고 열었어요');
      await refresh();
    });
  const open = (id: string) =>
    run('여는 중', async () => {
      await store.flush();
      onNotice(await invoke<string>('branch_switch', { id }));
      await refresh();
    });
  const merge = (id: string, update: boolean, picks?: Record<string, 'main' | 'branch'>) =>
    run(update ? '메인 변경을 가져오는 중' : '병합하는 중', async () => {
      await store.flush();
      if (!picks) {
        const dry = JSON.parse(await invoke<string>('branch_merge', { args: { id, dryRun: true }, update })) as { conflicts: Conflict[] };
        if (dry.conflicts.length) return setMerging({ id, conflicts: dry.conflicts, picks: {}, update });
      }
      const text = await invoke<string>('branch_merge', { args: { id, resolve: picks ?? {}, by: who }, update });
      setMerging(null);
      onNotice(text.split('\n').pop() ?? text);
      if (text.startsWith('주의')) window.alert(text);
      await refresh();
    });
  const archive = (b: Branch) =>
    run('보관하는 중', async () => {
      if (!window.confirm(`'${b.name}' 브랜치를 보관할까요? 목록에는 남고 더 열 수 없어요.`)) return;
      await invoke('branch_remove', { id: b.id, delete: false });
      await refresh();
    });

  const reviews = useMemo(() => doc.reviews ?? [], [doc.reviews]);
  const request = () =>
    run('요청하는 중', async () => {
      const reviewers = ask.reviewers
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean);
      const args = current ? { branch: current.id, title: `${current.name} 브랜치 검토` } : { frames: selectedFrame ? [selectedFrame] : [] };
      const r = await transport.library<{ doc: DesignDoc; message: string }>(store.get(), 'review_request', {
        ...args,
        reviewers,
        message: ask.message,
        by: who,
      });
      store.commit(r.doc);
      setAsk({ reviewers: '', message: '' });
      onNotice('검토를 요청했어요');
    });
  const decide = (r: ReviewRequest, decision: 'approve' | 'changes' | 'requested') =>
    run('기록하는 중', async () => {
      const op = decision === 'requested' ? 'review_request' : 'review_decide';
      const args = decision === 'requested' ? { id: r.id, by: who, message: comment[r.id] } : { id: r.id, decision, by: who, comment: comment[r.id] };
      const res = await transport.library<{ doc: DesignDoc; message: string }>(store.get(), op, args);
      store.commit(res.doc);
      setComment({ ...comment, [r.id]: '' });
      onNotice(res.message.split('\n')[0]);
    });

  return (
    <div className="text-check branch-panel" role="dialog" aria-label="브랜치와 검토">
      <header>
        <h3>브랜치·검토</h3>
        <button className="icon-btn" aria-label="브랜치와 검토 닫기" onClick={onClose}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <div className="branch-now">
        <Icon name="branch" size={14} />
        <span>
          지금 열린 것: <b>{current ? current.name : '메인'}</b>
        </span>
        {current && (
          <button className="link" disabled={Boolean(busy)} onClick={() => void open('main')}>
            메인으로
          </button>
        )}
      </div>
      <label className="branch-name">
        <span>내 이름</span>
        <input value={name} placeholder="디자이너" onChange={(e) => keepName(e.target.value)} aria-label="내 이름" />
      </label>
      {error && <p className="text-check-config-error">{error}</p>}
      {busy && <p className="text-check-note">{busy}…</p>}

      {merging && (
        <section className="check-preview" aria-label="충돌 고르기">
          <h4>충돌 {merging.conflicts.length}개: 메인과 브랜치가 둘 다 바꿨어요</h4>
          <ul className="text-check-list branch-conflicts">
            {merging.conflicts.map((c) => {
              const [kind] = c.key.split(':');
              return (
                <li key={c.key}>
                  <span className="text-check-message">
                    <b>{KIND[kind] ?? kind}</b> {c.name}
                    <span className="text-check-meta">메인: {c.main.join(', ')}</span>
                    <span className="text-check-meta">브랜치: {c.branch.join(', ')}</span>
                  </span>
                  <div className="segmented">
                    {(['main', 'branch'] as const).map((side) => (
                      <button
                        key={side}
                        className={merging.picks[c.key] === side ? 'active' : ''}
                        aria-pressed={merging.picks[c.key] === side}
                        onClick={() => setMerging({ ...merging, picks: { ...merging.picks, [c.key]: side } })}
                      >
                        {side === 'main' ? '메인 것' : '브랜치 것'}
                      </button>
                    ))}
                  </div>
                </li>
              );
            })}
          </ul>
          <div className="check-actions">
            <button
              className="primary"
              disabled={Boolean(busy) || merging.conflicts.some((c) => !merging.picks[c.key])}
              onClick={() => void merge(merging.id, merging.update, merging.picks)}
            >
              {merging.update ? '골라서 가져오기' : '골라서 병합'}
            </button>
            <button onClick={() => setMerging(null)}>취소</button>
          </div>
        </section>
      )}

      <section aria-label="브랜치">
        <h4 className="branch-title">브랜치</h4>
        {!current && (
          <div className="history-save">
            <input
              placeholder="브랜치 이름 (예: 홈 시안 B)"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && void create()}
            />
            <button className="primary" disabled={Boolean(busy)} onClick={() => void create()}>
              브랜치 만들기
            </button>
          </div>
        )}
        {state && !state.branches.length && <p className="text-check-note">아직 브랜치가 없어요. 메인을 그대로 두고 시안을 따로 고칠 때 만드세요.</p>}
        <ul className="history-list branch-list">
          {state?.branches
            .slice()
            .reverse()
            .map((b) => (
              <li key={b.id} className={b.id === state.current ? 'active' : ''}>
                <div className="branch-row">
                  <span className="history-label">{b.name}</span>
                  <span className={`check-chip ${b.status === 'active' ? 'named' : ''}`}>{STATUS[b.status]}</span>
                </div>
                <span className="text-check-meta">
                  {b.createdBy ?? '누군가'} · {when(b.createdAt)}
                  {b.mergedAt && ` · ${b.mergedBy ?? ''} 병합 ${when(b.mergedAt)}`}
                </span>
                {b.status === 'active' && (
                  <div className="check-actions">
                    {b.id !== state.current && (
                      <button disabled={Boolean(busy)} onClick={() => void open(b.id)}>
                        열기
                      </button>
                    )}
                    <button className="primary" disabled={Boolean(busy)} onClick={() => void merge(b.id, false)}>
                      메인에 병합
                    </button>
                    <button disabled={Boolean(busy)} onClick={() => void merge(b.id, true)}>
                      메인 변경 가져오기
                    </button>
                    {b.id !== state.current && (
                      <button disabled={Boolean(busy)} onClick={() => void archive(b)}>
                        보관
                      </button>
                    )}
                  </div>
                )}
              </li>
            ))}
        </ul>
      </section>

      <section aria-label="검토 요청">
        <h4 className="branch-title">검토 요청</h4>
        <p className="text-check-note">
          {current ? `'${current.name}' 브랜치` : selectedFrame ? `선택한 프레임(${selectedFrame})` : '캔버스에서 맨 위 프레임을 고른 뒤'} 검토를 요청해요.
        </p>
        <div className="review-ask">
          <input
            placeholder="검토할 사람 (쉼표로 구분)"
            value={ask.reviewers}
            onChange={(e) => setAsk({ ...ask, reviewers: e.target.value })}
            aria-label="검토할 사람"
          />
          <input placeholder="요청 내용 (선택)" value={ask.message} onChange={(e) => setAsk({ ...ask, message: e.target.value })} aria-label="요청 내용" />
          <button className="primary" disabled={Boolean(busy) || (!current && !selectedFrame)} onClick={() => void request()}>
            검토 요청
          </button>
        </div>
        <ul className="text-check-list review-list">
          {reviews
            .slice()
            .reverse()
            .map((r) => (
              <li key={r.id}>
                <div className="branch-row">
                  <span className="history-label">{r.title}</span>
                  <span className={`check-chip review-${r.status}`}>{STATUS[r.status]}</span>
                </div>
                <span className="text-check-meta">
                  {r.requestedBy} 요청 · {when(r.requestedAt)}
                  {r.reviewers.length > 0 && ` · 검토: ${r.reviewers.join(', ')}`}
                </span>
                {r.message && <span className="text-check-meta">“{r.message}”</span>}
                {r.history.map((h, i) => (
                  <span key={i} className="review-event">
                    <b>{h.by}</b> {DECISION[h.decision]} · {when(h.at)}
                    {h.comment && ` — ${h.comment}`}
                  </span>
                ))}
                {(r.status === 'open' || r.status === 'changes') && (
                  <div className="review-decide">
                    <input
                      placeholder="의견 (선택)"
                      aria-label={`${r.title} 의견`}
                      value={comment[r.id] ?? ''}
                      onChange={(e) => setComment({ ...comment, [r.id]: e.target.value })}
                    />
                    {r.status === 'changes' ? (
                      <button disabled={Boolean(busy)} onClick={() => void decide(r, 'requested')}>
                        다시 요청
                      </button>
                    ) : (
                      <>
                        <button className="primary" disabled={Boolean(busy)} onClick={() => void decide(r, 'approve')}>
                          승인
                        </button>
                        <button disabled={Boolean(busy)} onClick={() => void decide(r, 'changes')}>
                          수정 요청
                        </button>
                      </>
                    )}
                  </div>
                )}
              </li>
            ))}
        </ul>
      </section>
    </div>
  );
}
