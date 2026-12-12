import { useRef, useState } from 'react';
import type { DesignDoc } from './doc';
import { ColorField, NumberField, RemoveButton, Section } from './fields';
import { ModesSection } from './ModesSection';
import { moveToken, setModeValue, setOverride } from './modes';
import { transport } from './transport';
import {
  COLOR,
  collectionOf,
  collectionsOf,
  hasOwnValue,
  modeLabel,
  selectedModes,
  shownExtensions,
  tokenIdFor,
  tokensWithExtension,
  tokenRef,
  tokenVar,
  usesModes,
  valueIn,
  valueWith,
} from './tokens';
import type { Token, TokenKind, TokenValue } from './tokens';
import type { Store } from './useDesignDoc';

const KIND_LABEL: Record<TokenKind, string> = { color: '색', number: '숫자 (px)', string: '글자' };
const STARTER: Record<TokenKind, TokenValue> = { color: '#6366f1', number: 8, string: '' };

/** A number token value as the number field shows it; older files may hold it as a string ("4"). */
const asNumber = (v: TokenValue | undefined) => (typeof v === 'number' ? v : Number(v ?? 0) || 0);

/** A text input that commits on blur or Enter. */
function TextValue({ value, label, placeholder, onChange }: { value: string; label: string; placeholder?: string; onChange: (v: string) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <input
      className="text-input"
      aria-label={label}
      placeholder={placeholder}
      value={draft ?? value}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => {
        if (draft !== null && draft !== value) onChange(draft);
        setDraft(null);
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
    />
  );
}

/** One mode's value of a token (the first mode when `mode` is unset). Number tokens are edited and stored as numbers. */
function ValueField({ token, mode, onChange }: { token: Token; mode?: string; onChange: (v: TokenValue | undefined) => void }) {
  const own = mode === undefined || hasOwnValue(token, mode);
  const value = mode === undefined ? token.value : valueIn(token, mode);
  const label = `${token.name} ${mode ? `${modeLabel(mode)} 값` : '값'}`;
  if (!own)
    return (
      <button className="wide-btn" onClick={() => onChange(token.kind === 'number' ? asNumber(token.value) : String(token.value))}>
        + {modeLabel(mode!)} 값
      </button>
    );
  if (token.kind === 'color')
    return <ColorField label={label} value={String(value ?? '')} onChange={(v) => onChange(v.trim() === '' && mode ? undefined : v)} />;
  if (token.kind === 'number') return <NumberField label={mode ? modeLabel(mode) : 'px'} aria={label} value={asNumber(value)} onChange={onChange} />;
  return (
    <TextValue
      label={label}
      placeholder={mode ? `${modeLabel(mode)} 값` : '값'}
      value={String(value ?? '')}
      onChange={(v) => onChange(mode && v === '' ? undefined : v)}
    />
  );
}

/** Document settings shown while nothing is selected: the modes and the design values (tokens). */
export function TokensSection({ doc, store }: { doc: DesignDoc; store: Store }) {
  const tokens = doc.tokens ?? [];
  const collections = collectionsOf(doc);
  const shown = selectedModes(doc);
  const grouped = usesModes(doc);
  const setTokens = (next: Token[], merge = false) => {
    const { tokens: _old, ...rest } = store.get();
    store.commit(next.length ? { ...rest, tokens: next } : rest, { merge });
  };
  const edit = (id: string, fn: (t: Token) => Token, merge = false) =>
    setTokens(
      (store.get().tokens ?? []).map((t) => (t.id === id ? fn(t) : t)),
      merge,
    );
  const collectionFor = (t: Token) => collections.find((c) => c.id === collectionOf(t)) ?? collections[0];
  const picked = shownExtensions(doc);
  const extName = (id: string) => collections.find((c) => c.id === id)?.name ?? id;
  const viewOf = (t: Token) => {
    const ext = picked[collectionOf(t)];
    return ext ? (tokensWithExtension(doc, ext).find((x) => x.id === t.id) ?? t) : t;
  };
  const overridesOf = (t: Token) => {
    const ext = picked[collectionOf(t)];
    return ext ? (doc.tokenCollections?.find((c) => c.id === ext)?.overrides?.[t.id] ?? null) : null;
  };
  const changeValue = (t: Token, mode: string | undefined, v: TokenValue | undefined) => {
    const c = collectionFor(t);
    const ext = picked[collectionOf(t)];
    // While an extension shows, a value changed here is the extension's override; the token keeps its own.
    if (ext) return store.commit(setOverride(store.get(), ext, t.id, mode ?? c.modes[0], v), { merge: t.kind === 'number' });
    if (mode === undefined) return v !== undefined && edit(t.id, (x) => ({ ...x, value: v }), t.kind === 'number');
    edit(t.id, (x) => setModeValue(x, c, mode, v), t.kind === 'number');
  };
  const fileInput = useRef<HTMLInputElement>(null);
  const [dtcgNote, setDtcgNote] = useState('');
  const exportDtcg = async () => {
    try {
      const { text } = await transport.library<{ text: string }>(store.get(), 'dtcg_export');
      const r = await transport.exportFile('tokens.tokens.json', new TextEncoder().encode(text), 'application/json');
      setDtcgNote(r.path ? `DTCG로 내보냈어요: ${r.path}` : (r.error ?? ''));
    } catch (e) {
      setDtcgNote(String(e));
    }
  };
  const importDtcg = async (file: File) => {
    try {
      const text = await file.text();
      const r = await transport.library<{ doc: DesignDoc; summary: string; added: number; changed: number }>(store.get(), 'dtcg_import', { text });
      if (!r.added && !r.changed) return setDtcgNote(r.summary.split('\n')[0]);
      if (window.confirm(`${r.summary}\n\n가져올까요? ⌘Z로 되돌릴 수 있어요.`)) {
        store.commit(r.doc);
        setDtcgNote(r.summary.split('\n')[0]);
      }
    } catch (e) {
      setDtcgNote(`가져오지 못했어요: ${String(e)}`);
    }
  };
  const add = (kind: TokenKind, collection?: string) => {
    const name = `${KIND_LABEL[kind].split(' ')[0]} ${tokens.filter((t) => t.kind === kind).length + 1}`;
    const id = tokenIdFor(
      kind === 'color' ? 'color' : kind === 'number' ? 'space' : 'text',
      tokens.map((t) => t.id),
    );
    setTokens([...tokens, { id, name, kind, value: STARTER[kind], ...(collection && collection !== COLOR && { collection }) }]);
  };

  const row = (t: Token) => {
    const c = collectionFor(t);
    return (
      <div key={t.id} className="token-row" title={`--token-${t.id}`}>
        <input
          key={t.name}
          aria-label="디자인 값 이름"
          className="bp-name"
          defaultValue={t.name}
          onBlur={(e) => e.target.value !== t.name && edit(t.id, (x) => ({ ...x, name: e.target.value || x.name }))}
        />
        <ValueField token={viewOf(t)} onChange={(v) => changeValue(t, undefined, v)} />
        <RemoveButton label={`${t.name} 삭제`} onClick={() => setTokens(tokens.filter((x) => x.id !== t.id))} />
        {c.modes.slice(1).map(
          (m) =>
            (hasOwnValue(viewOf(t), m) || shown[c.id] === m) && (
              <div key={m} className="token-dark">
                <span className="muted">{modeLabel(m)}</span>
                <ValueField token={viewOf(t)} mode={m} onChange={(v) => changeValue(t, m, v)} />
              </div>
            ),
        )}
        {overridesOf(t) && (
          <div className="token-override">
            <span className="check-chip named">{extName(picked[collectionOf(t)])}에서 덮어씀</span>
            <button
              className="link"
              onClick={() => {
                let next = store.get();
                for (const m of Object.keys(overridesOf(t) ?? {})) next = setOverride(next, picked[collectionOf(t)], t.id, m, undefined);
                store.commit(next);
              }}
            >
              원래 값으로
            </button>
          </div>
        )}
        {grouped && (
          <select
            className="token-collection mode-select"
            aria-label={`${t.name} 컬렉션`}
            value={c.id}
            onChange={(e) =>
              edit(t.id, (x) =>
                moveToken(
                  x,
                  collections.find((k) => k.id === e.target.value)!,
                ),
              )
            }
          >
            {collections
              .filter((k) => !k.extends)
              .map((k) => (
                <option key={k.id} value={k.id}>
                  {k.name}
                </option>
              ))}
          </select>
        )}
      </div>
    );
  };

  const groups = grouped
    ? collections.map((c) => ({ key: c.id, title: c.name, list: tokens.filter((t) => collectionOf(t) === c.id) }))
    : (Object.keys(KIND_LABEL) as TokenKind[]).map((k) => ({ key: k, title: KIND_LABEL[k], list: tokens.filter((t) => t.kind === k) }));

  return (
    <>
      <ModesSection doc={doc} store={store} />
      <Section title="디자인 값">
        {!tokens.length && <p className="muted token-hint">색·간격·글자 값을 모아 두고 레이어에 연결합니다</p>}
        {groups.map(
          (g) =>
            g.list.length > 0 && (
              <div key={g.key} className="token-group">
                <div className="token-kind muted">{g.title}</div>
                {g.list.map(row)}
              </div>
            ),
        )}
        <div className="row three">
          {(Object.keys(KIND_LABEL) as TokenKind[]).map((kind) => (
            <button key={kind} className="wide-btn" onClick={() => add(kind)}>
              + {KIND_LABEL[kind].split(' ')[0]}
            </button>
          ))}
        </div>
        <div className="row two">
          <button className="wide-btn" disabled={!tokens.length} onClick={() => void exportDtcg()}>
            DTCG 내보내기
          </button>
          <button className="wide-btn" onClick={() => fileInput.current?.click()}>
            DTCG 가져오기
          </button>
          <input
            ref={fileInput}
            type="file"
            accept=".json,application/json"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = '';
              if (f) void importDtcg(f);
            }}
          />
        </div>
        {dtcgNote && <p className="muted token-hint">{dtcgNote}</p>}
      </Section>
    </>
  );
}

/**
 * Binds a style value to a design value of one kind. Picking "직접 입력" keeps what the binding showed as a plain
 * value. Hidden when the document has no design value of that kind.
 */
export function TokenPick({
  doc,
  kind,
  value,
  label,
  onChange,
}: {
  doc: DesignDoc;
  kind: TokenKind;
  value: unknown;
  label: string;
  onChange: (v: string | number) => void;
}) {
  const list = (doc.tokens ?? []).filter((t) => t.kind === kind);
  if (!list.length) return null;
  const bound = tokenRef(value);
  const pick = (id: string) => {
    if (id) return onChange(tokenVar(id));
    const token = list.find((t) => t.id === bound);
    if (!token) return;
    const v = valueWith(token, selectedModes(doc));
    onChange(kind === 'number' ? asNumber(v) : String(v));
  };
  return (
    <select className={`token-pick ${bound ? 'bound' : ''}`} aria-label={`${label} 디자인 값`} value={bound ?? ''} onChange={(e) => pick(e.target.value)}>
      <option value="">디자인 값 없음</option>
      {bound && !list.some((t) => t.id === bound) && <option value={bound}>없는 값: {bound}</option>}
      {list.map((t) => (
        <option key={t.id} value={t.id}>
          {t.name}
        </option>
      ))}
    </select>
  );
}
