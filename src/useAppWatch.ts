import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow, UserAttentionType } from '@tauri-apps/api/window';
import type { DesignDoc } from './doc';
import { specSourcesChanged } from './library';
import type { RefreshResult } from './library';
import { newActivity, noteMarks } from './notes';
import { renderFrame, toBase64 } from './frameRender';
import { history } from './history';
import { checkSite } from './siteRun';
import { transport } from './transport';
import type { Store } from './useDesignDoc';
import { isDesktop } from './workspace';

/**
 * Work the editor does on its own while a design is open: answering an agent's `check_site`, telling
 * about new review notes, and making spec sheets again when their component changes.
 */

const clip = (s: string, n = 30) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

/**
 * An agent's MCP `check_site`: the app says a request is waiting (and one may be waiting from before
 * the window loaded); the editor takes the requests, checks the site here, and sends each report back.
 */
export function useSiteCheckRequests(store: Store, onNotice: (text: string) => void) {
  useEffect(() => {
    if (!isDesktop()) return;
    let busy = Promise.resolve();
    const answer = (request: { id: string; page?: string; kind?: string; frame?: string; from?: string; to?: string; maxSize?: number }) =>
      (busy = busy.then(async () => {
        if (request.kind === 'render') {
          // diff_image: the frame of two versions as pictures; the server compares them.
          try {
            const docOf = (id?: string) => (!id || id === 'current' ? Promise.resolve(store.get()) : history.read(id));
            const [a, b] = await Promise.all([docOf(request.from), docOf(request.to)]);
            const size = request.maxSize ?? 800;
            const before = toBase64(await renderFrame(a, request.frame ?? '', size));
            const after = toBase64(await renderFrame(b, request.frame ?? '', size));
            await transport.siteCheckDone?.(request.id, { report: { before, after } });
          } catch (e) {
            await transport.siteCheckDone?.(request.id, { error: String(e) }).catch(() => {});
          }
          return;
        }
        onNotice('AI가 요청한 사이트 점검 중');
        try {
          // The top bar changes at most every few seconds: each change draws the whole editor again.
          let shown = 0;
          const report = await checkSite(store.get(), request.page ?? null, (step) => {
            if (Date.now() - shown < 3000) return;
            shown = Date.now();
            onNotice(`AI가 요청한 사이트 점검 중 ${step}`);
          });
          await transport.siteCheckDone?.(request.id, { report });
          onNotice(`사이트 점검을 AI에게 보냈어요 (규칙 ${report.summary.violations}개)`);
        } catch (e) {
          await transport.siteCheckDone?.(request.id, { error: String(e) }).catch(() => {});
          onNotice('사이트 점검을 하지 못했어요');
        }
      }));
    const take = () =>
      void invoke<{ id: string; page?: string; kind?: string }[]>('site_check_take')
        .then((list) => list.forEach(answer))
        .catch(() => {});
    take();
    const off = listen('site-check:pending', take);
    return () => void off.then((u) => u());
  }, [store, onNotice]);
}

/** The Dock badge and a bounce when the window is in the background (Tauri's own window calls). */
async function tellSystem(count: number, bounce: boolean) {
  if (!isDesktop()) return;
  const win = getCurrentWindow();
  await win.setBadgeCount(count > 0 ? count : undefined).catch(() => {});
  if (bounce && !(await win.isFocused().catch(() => true))) await win.requestUserAttention(UserAttentionType.Informational).catch(() => {});
}

/**
 * Notes and replies that came from outside (an agent through MCP, or another editor) since the panel
 * was last open: a line in the top bar, a count on the 메모 button, and the Dock badge.
 */
export function useNoteAlerts(doc: DesignDoc | null, store: Store, panelOpen: boolean, onNotice: (text: string) => void): number {
  const seen = useRef<ReturnType<typeof noteMarks> | null>(null);
  const [unseen, setUnseen] = useState(0);
  useEffect(() => {
    if (!doc) return;
    if (seen.current && store.lastExternal() === doc) {
      const { notes, replies } = newActivity(seen.current, doc);
      const count = notes.length + replies.length;
      if (count) {
        const first = notes[0] ?? replies[0];
        const latest = notes[0] ? first.text : (first.replies?.[first.replies.length - 1]?.text ?? '');
        const who = notes[0] ? first.author : (first.replies?.[first.replies.length - 1]?.author ?? '');
        onNotice(`${notes[0] ? '새 메모' : '새 답글'} · ${who}: ${clip(latest)}${count > 1 ? ` 외 ${count - 1}개` : ''}`);
        if (!panelOpen) setUnseen((u) => u + count);
        void tellSystem(panelOpen ? 0 : unseen + count, true);
      }
    }
    seen.current = noteMarks(doc);
    // Only a new document matters; the count is read when it changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc]);
  useEffect(() => {
    if (panelOpen && unseen) {
      setUnseen(0);
      void tellSystem(0, false);
    }
  }, [panelOpen, unseen]);
  return unseen;
}

/**
 * Spec sheets follow their main component: after an edit to a component a sheet shows (or to the
 * design values), the core makes the sheet again in a quiet moment. A sheet a person edited is left
 * alone, and the top bar says so once.
 */
export function useSpecRefresh(doc: DesignDoc | null, store: Store, onNotice: (text: string) => void) {
  const base = useRef<DesignDoc | null>(null);
  const told = useRef(new Set<string>());
  useEffect(() => {
    if (!doc) return;
    if (!base.current || !specSourcesChanged(base.current, doc)) {
      base.current = doc;
      return;
    }
    const timer = window.setTimeout(async () => {
      const current = store.get();
      let result: RefreshResult;
      try {
        result = await transport.library<RefreshResult>(current, 'refresh_specs', {});
      } catch {
        return;
      }
      // An edit made meanwhile runs this again.
      if (store.get() !== current) return;
      base.current = current;
      if (result.doc && result.refreshed.length) {
        store.commit(result.doc, { replace: true });
        base.current = result.doc;
        onNotice(`스펙 시트를 다시 만들었어요: ${result.refreshed.join(', ')}`);
      }
      const fresh = result.edited.filter((id) => !told.current.has(id));
      fresh.forEach((id) => told.current.add(id));
      if (fresh.length) onNotice(`손으로 고친 스펙 시트는 그대로 두었어요: ${fresh.join(', ')} (컴포넌트 탭에서 다시 만들 수 있어요)`);
    }, 1200);
    return () => window.clearTimeout(timer);
  }, [doc, store, onNotice]);
}
