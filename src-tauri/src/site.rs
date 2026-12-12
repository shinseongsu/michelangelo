//! The app's side of `check_site`: watches `<project>/.michelangelo/site-check/` while a project is
//! open and tells the editor window when a request arrives (event `site-check:pending`). The editor
//! takes the waiting requests itself (command `site_check_take`), so a request that comes while the
//! window is still loading is not lost, runs axe-core on the exported site, and sends the report back
//! (command `site_check_done`). The file protocol is in `michelangelo_shared::site_check`.

use std::path::Path;

use michelangelo_shared::site_check;
use notify::{RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};

/// Starts watching the request folder of `workspace`; dropping the watcher stops it.
pub fn watch(app: &AppHandle, workspace: &Path) -> Option<notify::RecommendedWatcher> {
    let dir = site_check::dir(workspace);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[michelangelo] site check folder: {e}");
        return None;
    }
    let handle = app.clone();
    let deliver = move || {
        let _ = handle.emit("site-check:pending", ());
    };
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if !event.kind.is_access() && event.paths.iter().any(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("request-"))) {
            deliver();
        }
    })
    .ok()?;
    watcher.watch(&dir, RecursiveMode::NonRecursive).ok()?;
    Some(watcher)
}
