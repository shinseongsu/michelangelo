import { useEffect, useRef, useState } from 'react';
import type { DesignDoc } from './doc';
import { transport } from './transport';
import { setBeforeLeave } from './workspace';

export interface Store {
  get(): DesignDoc;
  /**
   * Applies an edit. With `merge`, rapid edits such as scrubbing a value share one undo step; with
   * `replace`, the edit joins the last undo step (a follow-up the app makes, such as a spec sheet made again).
   */
  commit(next: DesignDoc, options?: { merge?: boolean; replace?: boolean }): void;
  /** The document as the last edit from outside (an agent, another editor) left it. */
  lastExternal(): DesignDoc | null;
  /** Records an undo step at the start of a drag. */
  begin(): void;
  /** Shows an in-progress drag without saving it. */
  preview(next: DesignDoc): void;
  save(): void;
  /** Writes a save that is still waiting, and resolves once the file holds the latest edit. */
  flush(): Promise<void>;
  undo(): void;
  redo(): void;
}

const EMPTY: DesignDoc = { version: 2, nodes: [] };

export function useDesignDoc() {
  const [doc, setDoc] = useState<DesignDoc | null>(null);
  const [errors, setErrors] = useState<string[]>([]);
  const [status, setStatus] = useState('불러오는 중');
  const storeRef = useRef<Store | null>(null);
  const externalRef = useRef<(next: DesignDoc) => void>(() => {});
  const invalidRef = useRef<(errors: string[]) => void>(() => {});

  if (!storeRef.current) {
    let current: DesignDoc | null = null;
    let external: DesignDoc | null = null;
    let lastEditAt = 0;
    let timer: number | undefined;
    let waiting = false;
    let writing: Promise<void> = Promise.resolve();
    const past: DesignDoc[] = [];
    let future: DesignDoc[] = [];
    // While someone else's edit has left the file invalid, saving would overwrite their work.
    let fileInvalid = false;

    const show = (next: DesignDoc) => {
      current = next;
      setDoc(next);
    };
    const record = () => {
      if (!current) return;
      past.push(current);
      if (past.length > 200) past.shift();
      future = [];
    };
    const write = async () => {
      waiting = false;
      if (!current) return;
      const result = await transport.save(current);
      setStatus(result.errors.length ? '저장 실패' : '저장됨');
      // A successful save replaces an invalid file, so its error no longer applies.
      setErrors(result.errors.length ? [`저장하지 못했습니다. 이 상태로 종료하면 변경 내용이 사라집니다.`, ...result.errors] : []);
    };
    const save = () => {
      window.clearTimeout(timer);
      waiting = false;
      setStatus('저장 중');
      if (fileInvalid) {
        setStatus('파일이 고쳐질 때까지 저장 보류');
        return;
      }
      waiting = true;
      timer = window.setTimeout(() => {
        writing = writing.then(write);
      }, 250);
    };
    const travel = (from: DesignDoc[], to: DesignDoc[]) => {
      const target = from.pop();
      if (!target || !current) return;
      to.push(current);
      lastEditAt = 0;
      show(target);
      save();
    };

    externalRef.current = (next) => {
      // The file is the source of truth: an external edit replaces any unsaved local change.
      window.clearTimeout(timer);
      waiting = false;
      fileInvalid = false;
      record();
      lastEditAt = 0;
      external = next;
      show(next);
      setErrors([]);
      setStatus('외부 변경 반영됨');
    };
    invalidRef.current = (errors) => {
      window.clearTimeout(timer);
      waiting = false;
      fileInvalid = true;
      setErrors(errors);
      setStatus('파일 오류');
    };
    storeRef.current = {
      get: () => current ?? EMPTY,
      commit(next, options) {
        if (!options?.replace) {
          if (!options?.merge || Date.now() - lastEditAt > 500) record();
          lastEditAt = options?.merge ? Date.now() : 0;
        }
        show(next);
        save();
      },
      begin() {
        record();
        lastEditAt = 0;
      },
      preview: show,
      lastExternal: () => external,
      save,
      async flush() {
        if (waiting) {
          window.clearTimeout(timer);
          writing = writing.then(write);
        }
        await writing;
      },
      undo: () => travel(past, future),
      redo: () => travel(future, past),
    };
  }

  useEffect(() => setBeforeLeave(() => storeRef.current!.flush()), []);

  useEffect(() => {
    transport.load().then(({ doc: loaded, errors: loadErrors }) => {
      if (loaded) {
        storeRef.current?.preview(loaded);
        setStatus('연결됨');
      } else {
        setErrors(loadErrors);
      }
    });
    const offUpdate = transport.onUpdate(({ doc: next }) => externalRef.current(next));
    const offError = transport.onError(({ errors: next }) => invalidRef.current(next));
    return () => {
      offUpdate();
      offError();
    };
  }, []);

  return { doc, errors, status, store: storeRef.current };
}
