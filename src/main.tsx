import '@fontsource-variable/inter';
import { Profiler, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { initCore } from './core';
import { Launcher } from './Launcher';
import { onRender } from './perf';
import { isDesktop, onMenu, workspace } from './workspace';
import type { WorkspaceInfo } from './workspace';
import './styles.css';

/** The desktop app shows the start screen until a design is open; the browser dev server always edits its file. */
function Root() {
  const [open, setOpen] = useState<WorkspaceInfo | null | undefined>(isDesktop() ? undefined : { path: '', name: '' });

  useEffect(() => {
    if (!isDesktop()) return;
    workspace.current().then(setOpen, () => setOpen(null));
  }, []);

  useEffect(() => {
    if (!isDesktop() || open === undefined) return;
    return onMenu((action) => {
      if (action === 'open') void workspace.choose();
      else if (open) void workspace.home();
    });
  }, [open]);

  if (open === undefined) return null;
  return open ? (
    <Profiler id="app" onRender={onRender}>
      <App workspaceName={open.name || undefined} />
    </Profiler>
  ) : (
    <Launcher />
  );
}

// The Rust core runs the design rules, so it loads before anything is drawn.
void initCore().then(() => createRoot(document.getElementById('root')!).render(<Root />));
