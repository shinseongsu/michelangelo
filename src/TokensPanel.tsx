import { useState } from 'react';
import type { DesignDoc } from './doc';
import { ColorField, NumberField, RemoveButton, Section } from './fields';
import { themedValue, tokenIdFor, tokenRef, tokenVar } from './tokens';
import type { Theme, Token, TokenKind, TokenValue } from './tokens';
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

/** The value or dark value of one token. Number tokens are edited and stored as numbers. */
function ValueField({ token, dark, onChange }: { token: Token; dark?: boolean; onChange: (v: TokenValue | undefined) => void }) {
  const value = dark ? token.dark : token.value;
  const label = `${token.name} ${dark ? '다크 값' : '값'}`;
  if (token.kind === 'color') {
    if (dark && value === undefined)
      return (
        <button className="wide-btn" onClick={() => onChange(String(token.value))}>
          + 다크 값
        </button>
      );
    return <ColorField label={label} value={String(value ?? '')} onChange={(v) => onChange(v.trim() === '' && dark ? undefined : v)} />;
  }
  if (token.kind === 'number') {
    if (dark && value === undefined)
      return (
        <button className="wide-btn" onClick={() => onChange(asNumber(token.value))}>
          + 다크 값
        </button>
      );
    return <NumberField label={dark ? '다크' : 'px'} aria={label} value={asNumber(value)} onChange={onChange} />;
  }
  return (
    <TextValue label={label} placeholder={dark ? '다크 값' : '값'} value={String(value ?? '')} onChange={(v) => onChange(dark && v === '' ? undefined : v)} />
  );
}

/** Document settings shown while nothing is selected: the theme and the design values (tokens). */
export function TokensSection({ doc, store }: { doc: DesignDoc; store: Store }) {
  const tokens = doc.tokens ?? [];
  const setTokens = (next: Token[], merge = false) => {
    const { tokens: _old, ...rest } = store.get();
    store.commit(next.length ? { ...rest, tokens: next } : rest, { merge });
  };
  const change = (id: string, patch: Partial<Token>, merge = false) =>
    setTokens(
      (store.get().tokens ?? []).map((t) => {
        if (t.id !== id) return t;
        const next = { ...t, ...patch };
        if (next.dark === undefined) delete next.dark;
        return next;
      }),
      merge,
    );
  const add = (kind: TokenKind) => {
    const name = `${KIND_LABEL[kind].split(' ')[0]} ${tokens.filter((t) => t.kind === kind).length + 1}`;
    const id = tokenIdFor(
      kind === 'color' ? 'color' : kind === 'number' ? 'space' : 'text',
      tokens.map((t) => t.id),
    );
    setTokens([...tokens, { id, name, kind, value: STARTER[kind] }]);
  };
  const setTheme = (theme: Theme) => {
    const { theme: _old, ...rest } = store.get();
    store.commit(theme === 'dark' || doc.theme !== undefined ? { ...rest, theme } : rest);
  };

  return (
    <>
      <Section title="테마">
        <div className="segmented wide">
          {(['light', 'dark'] as const).map((t) => (
            <button key={t} className={(doc.theme ?? 'light') === t ? 'active' : ''} aria-pressed={(doc.theme ?? 'light') === t} onClick={() => setTheme(t)}>
              {t === 'light' ? '라이트' : '다크'}
            </button>
          ))}
        </div>
      </Section>
      <Section title="디자인 값">
        {!tokens.length && <p className="muted token-hint">색·간격·글자 값을 모아 두고 레이어에 연결합니다</p>}
        {(Object.keys(KIND_LABEL) as TokenKind[]).map((kind) => {
          const list = tokens.filter((t) => t.kind === kind);
          if (!list.length) return null;
          return (
            <div key={kind} className="token-group">
              <div className="token-kind muted">{KIND_LABEL[kind]}</div>
              {list.map((t) => (
                <div key={t.id} className="token-row" title={`--token-${t.id}`}>
                  <input
                    key={t.name}
                    aria-label="디자인 값 이름"
                    className="bp-name"
                    defaultValue={t.name}
                    onBlur={(e) => e.target.value !== t.name && change(t.id, { name: e.target.value || t.name })}
                  />
                  <ValueField token={t} onChange={(v) => v !== undefined && change(t.id, { value: v }, kind === 'number')} />
                  <RemoveButton label={`${t.name} 삭제`} onClick={() => setTokens(tokens.filter((x) => x.id !== t.id))} />
                  {(doc.theme === 'dark' || t.dark !== undefined) && (
                    <div className="token-dark">
                      <span className="muted">다크</span>
                      <ValueField token={t} dark onChange={(v) => change(t.id, { dark: v }, kind === 'number')} />
                    </div>
                  )}
                </div>
              ))}
            </div>
          );
        })}
        <div className="row three">
          {(Object.keys(KIND_LABEL) as TokenKind[]).map((kind) => (
            <button key={kind} className="wide-btn" onClick={() => add(kind)}>
              + {KIND_LABEL[kind].split(' ')[0]}
            </button>
          ))}
        </div>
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
    const v = themedValue(token, doc.theme);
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
