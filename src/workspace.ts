import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

/** Which design folder is open, and the start screen's 최근 항목 (desktop app only). */

export interface WorkspaceInfo {
  path: string;
  name: string;
}

export interface RecentWorkspace {
  path: string;
  name: string;
  openedAt: number;
  /** False when the folder or its design file is gone. */
  exists: boolean;
  size?: number | null;
  modifiedAt?: number | null;
  /** The cover picture as a `data:` URL, once the editor has drawn one. */
  thumbnail?: string | null;
}

export type TemplateId = 'blank-web' | 'blank-mobile' | 'sample';

export const isDesktop = () => Boolean(window.__TAURI_INTERNALS__);

let beforeLeave: () => Promise<void> = async () => {};

/** The editor registers how to finish a pending save before another design replaces it. */
export function setBeforeLeave(flush: () => Promise<void>) {
  beforeLeave = flush;
  return () => {
    if (beforeLeave === flush) beforeLeave = async () => {};
  };
}

/** The page starts over for the newly opened design, so no editor state carries across. */
async function leaveThen(step: () => Promise<boolean | void>) {
  await beforeLeave();
  const changed = await step();
  if (changed !== false) window.location.reload();
}

export const workspace = {
  current: () => invoke<WorkspaceInfo | null>('workspace_current'),
  recents: () => invoke<RecentWorkspace[]>('workspace_recents'),
  open: (path: string) => leaveThen(() => invoke('workspace_open', { path })),
  choose: () => leaveThen(() => invoke<boolean>('workspace_choose')),
  create: (template: TemplateId) => leaveThen(() => invoke<boolean>('workspace_create', { template })),
  home: () => leaveThen(() => invoke('workspace_close')),
  rename: (path: string, name: string) => invoke('workspace_rename', { path, name }),
  forget: (path: string) => invoke('workspace_forget', { path }),
  reveal: (path: string) => invoke('workspace_reveal', { path }),
  /** JPEG bytes of the open design's cover frame. */
  saveThumbnail: (bytes: Uint8Array) => invoke('workspace_save_thumbnail', bytes),
};

/** 파일 > 시작 화면 / 폴더 열기 in the native menu. */
export function onMenu(handler: (action: 'home' | 'open') => void) {
  const off = listen<'home' | 'open'>('workspace:menu', (e) => handler(e.payload));
  return () => void off.then((unlisten) => unlisten());
}
