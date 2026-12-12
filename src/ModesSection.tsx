import { useState } from 'react';
import type { DesignDoc } from './doc';
import { Section } from './fields';
import { Icon } from './Icons';
import { freeModeName, PRESETS, putCollection, removeCollection, selectMode } from './modes';
import { COLOR, collectionOf, collectionsOf, modeLabel, selectedModes } from './tokens';
import type { TokenCollection } from './tokens';
import type { Store } from './useDesignDoc';

/**
 * 모드: each token collection with the mode the canvas, the preview, and the checks show (color is the theme), adding
 * a mode to a collection, and adding a collection (text size, motion, brand, or one of your own).
 */
export function ModesSection({ doc, store }: { doc: DesignDoc; store: Store }) {
  const collections = collectionsOf(doc);
  const shown = selectedModes(doc);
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
    const preset = PRESETS.find((p) => p.id === id);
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
            {c.id !== COLOR && used(c) === 0 && (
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
              </button>
            ))}
          </div>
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
        {PRESETS.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name} ({p.modes.map(modeLabel).join(' / ')})
          </option>
        ))}
        <option value="custom">직접 만들기</option>
      </select>
      <p className="muted token-hint">모드를 누르면 캔버스와 미리보기가 그 값으로 바뀌어요. 접근성 점검은 모든 색 모드를 함께 봐요.</p>
    </Section>
  );
}
