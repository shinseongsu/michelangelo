import { useState } from 'react';
import type { ExternalResult } from './library';
import { transport } from './transport';

/**
 * "다른 디자인 파일에서 찾기": the person picks a folder, and the app reads only the design files
 * inside it (never through symbolic links) to show where they use this token or component.
 */
export function ExternalUsages({ query }: { query: { token?: string; component?: string } }) {
  const [result, setResult] = useState<{ folder: string; result: ExternalResult } | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  if (!transport.externalUsages || !transport.chooseFolder) return null;

  const pick = async () => {
    setError('');
    const folder = await transport.chooseFolder!('다른 디자인이 있는 폴더 고르기');
    if (!folder) return;
    setBusy(true);
    try {
      setResult({ folder, result: (await transport.externalUsages!(folder, query)) as ExternalResult });
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };

  const r = result?.result;
  return (
    <section className="check-preview" aria-label="다른 디자인 파일">
      <div className="check-actions">
        <button disabled={busy} onClick={() => void pick()}>
          {busy ? '찾는 중…' : '다른 디자인 파일에서 찾기'}
        </button>
      </div>
      {error && <p className="text-check-config-error">{error}</p>}
      {r && (
        <>
          <p className="text-check-meta">
            {result.folder} · 디자인 파일 {r.searched}개 중 {r.filesUsingIt}개가 써요
          </p>
          <ul>
            {r.files.map((f) => (
              <li key={f.file}>
                <code>{f.file}</code>
                <span>
                  {f.error
                    ? f.error
                    : !f.defined
                      ? '정의 없음'
                      : `${f.count ?? 0}곳${f.matchedBy === 'name' ? ' · 이름으로 찾음' : ''}${
                          f.sameValue === false ? ` · 값이 달라요 (${String(f.value)})` : f.sameStructure === false ? ' · 구조가 달라요' : ''
                        }`}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
