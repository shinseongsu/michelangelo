import type { DesignNode } from './doc';
import { Section } from './fields';
import { frameHash, markReady, READY } from './review';
import type { Store } from './useDesignDoc';

const when = (iso?: string) => (iso ? new Date(iso).toLocaleString('ko-KR', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' }) : '');

/** 검토: marks a top-level frame as reviewed, and shows when it changed since. */
export function ReviewSection({ frame, store }: { frame: DesignNode; store: Store }) {
  const ready = frame.status === READY;
  const changed = ready && frame.readyHash !== frameHash(store.get(), frame);
  const mark = (on: boolean) => store.commit(markReady(store.get(), frame.id, on));
  return (
    <Section title="검토">
      {!ready && (
        <button className="wide-btn" onClick={() => mark(true)}>
          검토 완료로 표시
        </button>
      )}
      {ready && (
        <>
          <p className={`review-line ${changed ? 'changed' : 'ready'}`}>
            {changed ? `검토 완료(${when(frame.readyAt)}) 뒤에 바뀌었어요` : `검토 완료 · ${when(frame.readyAt)}`}
            {frame.readyBy && ` · ${frame.readyBy} 승인`}
          </p>
          <div className="row">
            {changed && (
              <button className="wide-btn" onClick={() => mark(true)}>
                다시 검토 완료
              </button>
            )}
            <button className="wide-btn" onClick={() => mark(false)}>
              표시 떼기
            </button>
          </div>
        </>
      )}
    </Section>
  );
}
