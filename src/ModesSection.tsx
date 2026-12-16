import { useState } from 'react';
import type { DesignDoc } from './doc';
import { Section } from './fields';
import { Icon } from './Icons';
import {
  addExtension,
  freeModeName,
  pickExtension,
  modePresets,
  putCollection,
  removeCollection,
  removeExtension,
  selectMode,
  viewportFromBreakpoints,
} from './modes';
import { COLOR, collectionOf, collectionsOf, modeLabel, rootOf, selectedModes, shownExtensions } from './tokens';
import type { TokenCollection } from './tokens';
import type { Store } from './useDesignDoc';

/**
 * 모드: each token collection with the mode the canvas, the preview, and the checks show (color is the theme), adding
 * a mode to a collection, and adding a collection (text size, motion, brand, or one of your own).
 */
export function ModesSection({ doc, store }: { doc: DesignDoc; store: Store }) {
  const all = collectionsOf(doc);
  const collections = all.filter((c) => !c.extends);
  const shown = selectedModes(doc);
  const picked = shownExtensions(doc);
  const [extending, setExtending] = useState<string | null>(null);
  const extensionsOf = (c: TokenCollection) => all.filter((x) => x.extends && rootOf(all, x.id) === c.id);
  const addExt = (c: TokenCollection) => {
    if (draft.trim()) commit(addExtension(store.get(), c.id, draft));
    setExtending(null);
    setDraft('');
  };
  const fitViewport = (c: TokenCollection) => {
    const v = viewportFromBreakpoints(store.get(), c);
    if (typeof v === 'string') return window.alert(v);
    commit(putCollection(store.get(), { ...c, viewport: v }));
  };
  const widthOf = (c: TokenCollection, m: string) => (c.viewport?.[m] !== undefined ? ` ${c.viewport[m]}+` : '');
  const [adding, setAdding] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const commit = (next: DesignDoc) => store.commit(next);
  const used = (c: TokenCollection) => (doc.tokens ?? []).filter((t) => collectionOf(t) === c.id).length;

  const addMode = (c: TokenCollection) => {
    if (!draft.trim()) return setAdding(null);
    const mode = freeModeName(c, draft);
    const media = mode === 'dark' ? { ...c.media, dark: '(prefers-color-scheme: dark)' } : c.media;
    commit(selectMode(putCollection(store.get(), { ...c, modes: [...c.modes, mode], ...(media && { media }) }), c.id, mode));
    setAdding(null);
    setDraft('');
  };
  const removeMode = (c: TokenCollection, mode: string) => {
    const n = used(c);
    if (n && !window.confirm(`${c.name}의 ${modeLabel(mode)} 모드를 빼면 토큰 ${n}개의 ${modeLabel(mode)} 값이 지워져요.`)) return;
    const media = c.media && Object.fromEntries(Object.entries(c.media).filter(([m]) => m !== mode));
    commit(putCollection(store.get(), { ...c, modes: c.modes.filter((m) => m !== mode), media }));
  };
  const addCollection = (id: string) => {
    const preset = modePresets().find((p) => p.id === id);
    const taken = new Set(collections.map((c) => c.id));
    let c: TokenCollection = preset ?? { id: 'set', name: '새 컬렉션', modes: ['default', 'other'] };
    for (let i = 2; taken.has(c.id); i++) c = { ...c, id: `${preset?.id ?? 'set'}-${i}`, name: `${c.name.replace(/ \d+$/, '')} ${i}` };
    commit(putCollection(store.get(), c));
  };

  return (
    <Section title="모드">
      {collections.map((c) => (
        <div key={c.id} className="mode-row">
          <div className="mode-head">
            <span>{c.name}</span>
            <button className="icon-btn" aria-label={`${c.name}에 모드 추가`} title="모드 추가" onClick={() => setAdding(adding === c.id ? null : c.id)}>
              <Icon name="plus" size={12} />
            </button>
            {shown[c.id] !== c.modes[0] && (
              <button className="link mode-drop" title={`${modeLabel(shown[c.id])} 모드와 그 값을 빼요`} onClick={() => removeMode(c, shown[c.id])}>
                {modeLabel(shown[c.id])} 빼기
              </button>
            )}
            <button
              className="icon-btn"
              aria-label={`${c.name} 확장 만들기`}
              title="확장 만들기 (값 일부만 덮어쓰는 브랜드·테마)"
              onClick={() => setExtending(extending === c.id ? null : c.id)}
            >
              <Icon name="instance" size={12} />
            </button>
            {c.id !== COLOR && used(c) === 0 && !extensionsOf(c).length && (
              <button className="icon-btn" aria-label={`${c.name} 컬렉션 삭제`} title="컬렉션 삭제" onClick={() => commit(removeCollection(store.get(), c.id))}>
                <Icon name="minus" size={12} />
              </button>
            )}
          </div>
          <div className="segmented wide">
            {c.modes.map((m) => (
              <button
                key={m}
                className={shown[c.id] === m ? 'active' : ''}
                aria-pressed={shown[c.id] === m}
                title={c.media?.[m] ? `내보낸 사이트에서 ${c.media[m]}일 때 켜져요` : undefined}
                onClick={() => commit(selectMode(store.get(), c.id, m))}
              >
                {modeLabel(m)}
                {widthOf(c, m)}
              </button>
            ))}
          </div>
          {c.viewport && (
            <p className="muted token-hint mode-note">
              화면 너비에 따라 저절로 바뀌어요. 캔버스의 프레임·브레이크포인트도 자기 너비의 모드로 보여요.{' '}
              <button className="link" onClick={() => fitViewport(c)}>
                브레이크포인트에 맞추기
              </button>
            </p>
          )}
          {c.fontScale && (
            <p className="muted token-hint mode-note">
              글자 배율 {c.modes.map((m) => `${modeLabel(m)} ×${c.fontScale?.[m] ?? 1}`).join(' · ')} — 문구 점검이 모드마다 그려 봐요.
            </p>
          )}
          {extensionsOf(c).length > 0 && <span className="muted mode-ext-label">확장</span>}
          {extensionsOf(c).length > 0 && (
            <div className="segmented wide mode-ext" aria-label={`${c.name} 확장`}>
              <button className={!picked[c.id] ? 'active' : ''} aria-pressed={!picked[c.id]} onClick={() => commit(pickExtension(store.get(), c.id, null))}>
                기본
              </button>
              {extensionsOf(c).map((x) => (
                <button
                  key={x.id}
                  className={picked[c.id] === x.id ? 'active' : ''}
                  aria-pressed={picked[c.id] === x.id}
                  title={`${x.name}: 토큰 ${Object.keys(x.overrides ?? {}).length}개를 덮어써요`}
                  onClick={() => commit(pickExtension(store.get(), c.id, x.id))}
                  onDoubleClick={() => window.confirm(`${x.name} 확장을 지울까요? 덮어쓴 값도 함께 지워져요.`) && commit(removeExtension(store.get(), x.id))}
                >
                  {x.name}
                </button>
              ))}
            </div>
          )}
          {extending === c.id && (
            <input
              autoFocus
              className="text-input"
              aria-label={`${c.name} 확장 이름`}
              placeholder="확장 이름 (예: 브랜드 B)"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={() => addExt(c)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') addExt(c);
                if (e.key === 'Escape') setExtending(null);
              }}
            />
          )}
          {adding === c.id && (
            <input
              autoFocus
              className="text-input"
              aria-label={`${c.name} 새 모드 이름`}
              placeholder="새 모드 이름 (영문, 예: dim)"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={() => addMode(c)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') addMode(c);
                if (e.key === 'Escape') setAdding(null);
              }}
            />
          )}
        </div>
      ))}
      <select className="mode-select" aria-label="컬렉션 추가" value="" onChange={(e) => e.target.value && addCollection(e.target.value)}>
        <option value="">+ 컬렉션 추가</option>
        {modePresets().map((p) => (
          <option key={p.id} value={p.id}>
            {p.name} ({p.modes.map(modeLabel).join(' / ')})
          </option>
        ))}
        <option value="custom">직접 만들기</option>
      </select>
      <p className="muted token-hint">모드를 누르면 캔버스와 미리보기가 그 값으로 바뀌어요. 접근성 점검은 모든 색 모드와 확장을 함께 봐요.</p>
    </Section>
  );
}
