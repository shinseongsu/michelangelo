import { useEffect, useMemo, useState } from 'react';
import './system.css';
import type { DesignDoc } from './doc';
import { Icon } from './Icons';
import { CHECK_STATUS, impactLine, mainComponents, placeFrame, specFileName, usageLine, validTokenId } from './library';
import { ExternalUsages } from './ExternalUsages';
import { SystemReportView } from './SystemReport';
import type { ComponentSpec, GeneratedFrame, RenameResult, UnusedResult, Usage, UsageResult } from './library';
import { transport } from './transport';

export type SystemTab = 'report' | 'tokens' | 'components' | 'unused';

const TABS: { id: SystemTab; label: string }[] = [
  { id: 'report', label: '현황' },
  { id: 'tokens', label: '토큰' },
  { id: 'components', label: '컴포넌트' },
  { id: 'unused', label: '안 쓰는 것' },
];

const STATE_LABEL: Record<string, string> = { pressed: '눌림', disabled: '비활성', hover: '올림', focus: '포커스', selected: '선택', loading: '불러오는 중' };

interface Props {
  doc: DesignDoc;
  tab: SystemTab;
  setTab: (tab: SystemTab) => void;
  currentPage: string;
  /** Opens with this token or component chosen (scripted screenshots). */
  startWith?: string;
  onCommit: (doc: DesignDoc) => void;
  onReveal: (target: { nodeId: string; context?: string | null; page?: string }) => void;
  onNotice: (text: string) => void;
  onClose: () => void;
}

/** 디자인 시스템 panel: where tokens and components are used, renaming tokens, unused ones, the token palette, and component specs. */
export function SystemPanel({ doc, tab, setTab, currentPage, startWith, onCommit, onReveal, onNotice, onClose }: Props) {
  const [picked, setPicked] = useState<string | null>(startWith ?? null);
  const [usage, setUsage] = useState<{ doc: DesignDoc; key: string; result: UsageResult } | null>(null);
  const [spec, setSpec] = useState<ComponentSpec | null>(null);
  const [unused, setUnused] = useState<{ doc: DesignDoc; result: UnusedResult } | null>(null);
  const [rename, setRename] = useState({ to: '', preview: null as RenameResult | null });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [filter, setFilter] = useState('');
  const tokens = useMemo(() => doc.tokens ?? [], [doc.tokens]);
  const mains = useMemo(() => mainComponents(doc), [doc]);

  const ask = async <T,>(op: string, args: Record<string, unknown>, target = doc): Promise<T | null> => {
    setBusy(true);
    setError('');
    try {
      return await transport.library<T>(target, op, args);
    } catch (e) {
      setError(String(e));
      return null;
    } finally {
      setBusy(false);
    }
  };

  const look = async (key: string, kind: SystemTab, target = doc) => {
    setPicked(key);
    setRename({ to: key, preview: null });
    setSpec(null);
    const result = await ask<UsageResult>('usages', kind === 'tokens' ? { token: key, limit: 200 } : { component: key, limit: 200 }, target);
    if (result) setUsage({ doc: target, key, result });
    if (kind === 'components') setSpec(await ask<ComponentSpec>('spec', { id: key }, target));
  };

  // Opening a tab with a chosen token or component looks it up once.
  useEffect(() => {
    if (startWith) void look(startWith, tab);
    if (tab === 'unused') void ask<UnusedResult>('unused', {}).then((r) => r && setUnused({ doc, result: r }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab]);

  const switchTab = (next: SystemTab) => {
    setPicked(null);
    setUsage(null);
    setSpec(null);
    setFilter('');
    setTab(next);
  };

  const generate = async (op: 'palette' | 'spec_sheet', args: Record<string, unknown>) => {
    const made = await ask<GeneratedFrame>(op, { ...args, page: currentPage });
    if (!made) return;
    onCommit(placeFrame(doc, made.frame));
    onNotice(made.replaced ? '프레임을 다시 만들었어요' : '프레임을 만들었어요');
    onReveal({ nodeId: made.frame.id, page: made.frame.page });
  };

  /** 코드에서 가져오기: a main component made from a code component's props, or new props added to the one connected to it. */
  const importCode = async () => {
    if (!transport.pickSource) return;
    setError('');
    try {
      const file = await transport.pickSource();
      if (!file) return;
      const made = await ask<{ doc: DesignDoc; message: string }>('code_import', { text: file.text, path: file.path, page: currentPage });
      if (!made) return;
      onCommit(made.doc);
      onNotice(made.message.split('\n')[0]);
      const main = mainComponents(made.doc).find((m) => m.code?.source === file.path);
      if (main) {
        onReveal({ nodeId: main.id, page: main.page });
        void look(main.id, 'components', made.doc);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const stale = Boolean(usage && usage.doc !== doc);
  const usages: Usage[] = usage?.key === picked ? usage.result.usages : [];

  const usageList = usage && usage.key === picked && (
    <section className="check-preview system-usages" aria-label="사용 현황">
      <h4>{usageLine(usage.result)}</h4>
      {impactLine(usage.result) && <p className="text-check-hint">{impactLine(usage.result)}</p>}
      {usage.result.byVariant && Object.keys(usage.result.byVariant).length > 1 && (
        <div className="check-chips">
          {Object.entries(usage.result.byVariant).map(([v, n]) => (
            <span key={v} className="check-chip">
              {v} {n}
            </span>
          ))}
        </div>
      )}
      {stale && (
        <button className="link" onClick={() => void look(usage.key, tab)}>
          바뀐 디자인으로 다시 찾기
        </button>
      )}
      <ul className="text-check-list">
        {usages.map((u) => (
          <li key={`${u.path}`}>
            <button onClick={() => onReveal({ nodeId: u.nodeId, context: u.context ?? null, page: u.page })}>
              <span className="text-check-message">{u.name ?? u.nodeId}</span>
              <span className="text-check-meta">
                {u.via === 'instance' || u.via === 'values' ? `${u.via === 'values' ? '바깥 인스턴스가 고른 ' : ''}변형 ${u.variant ?? picked}` : u.via}
                {u.context ? ` · ${u.context}` : ''}
                {u.inComponent && u.inComponent !== u.nodeId ? ` · ${u.inComponent} 안` : ''}
              </span>
            </button>
          </li>
        ))}
      </ul>
      {usage.result.truncated ? <p className="text-check-note">외 {usage.result.truncated}곳</p> : null}
    </section>
  );

  const renameBox = tab === 'tokens' && picked && (
    <section className="check-preview" aria-label="토큰 이름 바꾸기">
      <h4>이름 바꾸기</h4>
      <div className="note-close-row">
        <input aria-label="새 토큰 id" value={rename.to} onChange={(e) => setRename({ to: e.target.value, preview: null })} />
        <button
          disabled={busy || !validTokenId(rename.to) || rename.to === picked}
          onClick={async () => {
            const preview = await ask<RenameResult>('rename_token', { from: picked, to: rename.to });
            if (preview) setRename({ to: rename.to, preview });
          }}
        >
          미리보기
        </button>
      </div>
      {!validTokenId(rename.to) && <p className="text-check-config-error">영문·숫자·_·-로만 써 주세요</p>}
      {rename.preview && (
        <>
          <p>바뀌는 곳 {rename.preview.changes.length}개</p>
          <ul>
            {rename.preview.changes.slice(0, 40).map((c) => (
              <li key={c.path}>
                <code>{c.path}</code>
              </li>
            ))}
          </ul>
          <div className="check-actions">
            <button
              className="primary"
              onClick={() => {
                onCommit(rename.preview!.doc);
                onNotice(`토큰 ${picked} → ${rename.to}`);
                void look(rename.to, 'tokens', rename.preview!.doc);
              }}
            >
              {rename.preview.changes.length}곳 바꾸기
            </button>
          </div>
        </>
      )}
    </section>
  );

  const specBox = tab === 'components' && spec && spec.id === picked && (
    <section className="check-preview" aria-label="컴포넌트 스펙">
      <h4>스펙</h4>
      {spec.variantAxes.map((a) => (
        <p key={a.name}>
          {a.name}: {a.values.join(' / ')}
        </p>
      ))}
      <p>
        속성 {spec.properties.length}개 · 토큰 {spec.tokens.length}개 · 변형 {spec.variants.length}개
      </p>
      <p className="text-check-meta">
        {Object.entries(spec.states)
          .map(([k, s]) => `${STATE_LABEL[k] ?? k} ${s.has ? '있음' : '없음'}`)
          .join(' · ')}
      </p>
      {spec.checklist && (
        <ul className="spec-checklist" aria-label="체크리스트">
          {spec.checklist.map((c) => (
            <li key={c.id} className={c.status}>
              <b>{CHECK_STATUS[c.status]}</b> {c.label} <span className="text-check-meta">{c.detail}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="check-actions">
        <button className="primary" disabled={busy} onClick={() => void generate('spec_sheet', { id: spec.id })}>
          스펙 시트 만들기
        </button>
        <button
          disabled={busy}
          onClick={async () => {
            const md = await ask<{ markdown: string }>('spec_markdown', { id: spec.id });
            if (!md) return;
            const saved = await transport.exportFile(specFileName(spec), new TextEncoder().encode(md.markdown), 'text/markdown');
            if (saved.path) onNotice(`저장함: ${saved.path}`);
            if (saved.error) setError(saved.error);
          }}
        >
          Markdown 저장
        </button>
        <button
          disabled={busy}
          onClick={async () => {
            const y = await ask<{ yaml: string }>('spec_yaml', { id: spec.id });
            if (!y) return;
            const saved = await transport.exportFile(specFileName(spec).replace(/\.md$/, '.yaml'), new TextEncoder().encode(y.yaml), 'application/yaml');
            if (saved.path) onNotice(`저장함: ${saved.path}`);
            if (saved.error) setError(saved.error);
          }}
        >
          YAML 저장
        </button>
      </div>
    </section>
  );

  const q = filter.trim().toLowerCase();
  return (
    <div className="text-check system-panel" role="dialog" aria-label="디자인 시스템">
      <header>
        <h3>디자인 시스템</h3>
        <button className="icon-btn" aria-label="디자인 시스템 닫기" onClick={onClose}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <div className="segmented check-tabs system-tabs" role="tablist" aria-label="보기">
        {TABS.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={tab === t.id ? 'active' : ''} onClick={() => switchTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {error && <p className="text-check-config-error">{error}</p>}
      {busy && <p className="text-check-note">찾는 중…</p>}
      {tab === 'report' && <SystemReportView doc={doc} onReveal={onReveal} />}
      {tab === 'tokens' &&
        (tokens.length ? (
          <>
            <div className="check-actions">
              <button className="primary" disabled={busy} onClick={() => void generate('palette', {})}>
                팔레트 프레임 만들기
              </button>
            </div>
            <ul className="system-list">
              {tokens.map((t) => (
                <li key={t.id}>
                  <button className={picked === t.id ? 'active' : ''} onClick={() => void look(t.id, 'tokens')}>
                    {t.kind === 'color' ? (
                      <i className="swatch" style={{ background: String(t.value) }} />
                    ) : (
                      <i className="system-kind">{t.kind === 'number' ? '#' : 'Aa'}</i>
                    )}
                    <span>{t.name}</span>
                    <code>{t.id}</code>
                  </button>
                  {picked === t.id && (
                    <div className="system-detail">
                      {usageList}
                      {renameBox}
                      <ExternalUsages query={{ token: t.id }} />
                    </div>
                  )}
                </li>
              ))}
            </ul>
          </>
        ) : (
          <p className="text-check-note">이 디자인에는 토큰이 없어요. 디자인 패널에서 디자인 값을 만들 수 있어요.</p>
        ))}
      {tab === 'components' && (
        <>
          <div className="system-row">
            <input className="system-filter" placeholder={`컴포넌트 ${mains.length}개에서 찾기`} value={filter} onChange={(e) => setFilter(e.target.value)} />
            {transport.pickSource && (
              <button
                className="wide-btn"
                disabled={busy}
                title="코드 컴포넌트 파일(.tsx·.vue·.svelte)의 props로 메인 컴포넌트를 만들어요"
                onClick={() => void importCode()}
              >
                코드에서 가져오기
              </button>
            )}
          </div>
          <ul className="system-list">
            {mains
              .filter((m) => !q || (m.name ?? '').toLowerCase().includes(q) || m.id.toLowerCase().includes(q) || m.id === picked)
              .slice(0, 200)
              .map((m) => (
                <li key={m.id}>
                  <button className={picked === m.id ? 'active' : ''} onClick={() => void look(m.id, 'components')}>
                    <Icon name="component" size={12} />
                    <span>{m.name ?? m.id}</span>
                    <code>{m.id}</code>
                  </button>
                  {picked === m.id && (
                    <div className="system-detail">
                      {usageList}
                      {specBox}
                      <ExternalUsages query={{ component: m.id }} />
                    </div>
                  )}
                </li>
              ))}
          </ul>
        </>
      )}
      {tab === 'unused' && unused && (
        <>
          {unused.doc !== doc && (
            <button className="link" onClick={() => void ask<UnusedResult>('unused', {}).then((r) => r && setUnused({ doc, result: r }))}>
              바뀐 디자인으로 다시 찾기
            </button>
          )}
          <UnusedList title="토큰" items={unused.result.tokens.map((t) => ({ key: t.id, label: t.name, meta: t.id }))} />
          <UnusedList
            title="컴포넌트"
            items={unused.result.components.map((c) => ({ key: c.id, label: c.name, meta: c.id, onClick: () => onReveal({ nodeId: c.id, page: c.page }) }))}
          />
          <UnusedList
            title="변형"
            items={unused.result.variants.map((v) => ({
              key: v.id,
              label: Object.values(v.values ?? {}).join(', ') || v.id,
              meta: `${v.component} · ${v.id}`,
              onClick: () => onReveal({ nodeId: v.component, context: v.id, page: v.page }),
            }))}
          />
        </>
      )}
    </div>
  );
}

function UnusedList({ title, items }: { title: string; items: { key: string; label: string; meta: string; onClick?: () => void }[] }) {
  return (
    <section className="check-preview" aria-label={`안 쓰는 ${title}`}>
      <h4>
        {title} {items.length}개
      </h4>
      {!items.length && <p className="text-check-note">모두 쓰이고 있어요</p>}
      <ul className="text-check-list">
        {items.slice(0, 100).map((i) => (
          <li key={i.key}>
            <button onClick={i.onClick} disabled={!i.onClick}>
              <span className="text-check-message">{i.label}</span>
              <span className="text-check-meta">{i.meta}</span>
            </button>
          </li>
        ))}
      </ul>
      {items.length > 100 && <p className="text-check-note">외 {items.length - 100}개</p>}
    </section>
  );
}
