//! Keeps design/page.json and the editor in step: loads and saves it, and reports edits made by
//! anything else (agents, text editors) while ignoring the app's own writes. Reading and
//! validating the text is the Rust core's job (`michelangelo_core::parse_doc`, used in lib.rs).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use michelangelo_shared::atomic_write;
use notify::{RecursiveMode, Watcher};

pub struct DesignSync {
    file: PathBuf,
    /// What the file held when this app last read or wrote it.
    last: Mutex<Option<String>>,
}

/// Something changed on disk: the new text, or why it could not be read.
pub type Change = Result<String, String>;

impl DesignSync {
    pub fn new(file: PathBuf) -> Self {
        Self { file, last: Mutex::new(None) }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn load(&self) -> std::io::Result<String> {
        let text = std::fs::read_to_string(&self.file)?;
        *self.last.lock().unwrap() = Some(text.clone());
        Ok(text)
    }

    /// Saves text the Rust core has already validated and formatted, through a temporary file and a rename.
    pub fn save(&self, text: &str) -> std::io::Result<()> {
        let mut last = self.last.lock().unwrap();
        *last = Some(text.to_string());
        atomic_write(&self.file, text)
    }

    /// Reads the file after a change event. `None` means nothing new (for example, our own write).
    pub fn check(&self) -> Option<Change> {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(e) => return Some(Err(format!("파일을 읽을 수 없습니다: {e}"))),
        };
        let mut last = self.last.lock().unwrap();
        if last.as_deref() == Some(text.as_str()) {
            return None;
        }
        *last = Some(text.clone());
        Some(Ok(text))
    }
}

/// Watches the folder rather than the file, since editors often save by replacing the file, which
/// ends a watch on the file itself. Events are coalesced for `debounce` before the file is read.
pub fn watch(sync: Arc<DesignSync>, debounce: Duration, on_change: impl Fn(Change) + Send + 'static) -> notify::Result<notify::RecommendedWatcher> {
    let dir = sync.file().parent().expect("design dir").to_path_buf();
    let name = sync.file().file_name().expect("design file name").to_owned();
    let (tx, rx) = mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if event.kind.is_access() {
            return;
        }
        if event.paths.is_empty() || event.paths.iter().any(|p| p.file_name() == Some(name.as_os_str())) {
            let _ = tx.send(());
        }
    })?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;
    std::thread::Builder::new()
        .name("design-watch".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                while rx.recv_timeout(debounce).is_ok() {}
                if let Some(change) = sync.check() {
                    on_change(change);
                }
            }
        })
        .expect("watch thread");
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, Arc<DesignSync>) {
        let dir = tempfile::tempdir().unwrap();
        // FSEvents reports canonical paths (/private/var/...), so watch the canonical folder.
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("design")).unwrap();
        fs::write(root.join("design/page.json"), "{\"v\":0}\n").unwrap();
        (dir, Arc::new(DesignSync::new(root.join("design/page.json"))))
    }

    #[test]
    fn own_writes_are_not_reported() {
        let (_dir, sync) = setup();
        assert_eq!(sync.load().unwrap(), "{\"v\":0}\n");
        assert_eq!(sync.check(), None);
        sync.save("{\"v\":1}\n").unwrap();
        assert_eq!(sync.check(), None);
        fs::write(sync.file(), "{\"v\":2}\n").unwrap();
        assert_eq!(sync.check(), Some(Ok("{\"v\":2}\n".into())));
        assert_eq!(sync.check(), None, "the same external text is reported once");
    }

    #[test]
    fn save_is_atomic_and_leaves_no_temp_file() {
        let (_dir, sync) = setup();
        sync.save("{\"saved\":true}\n").unwrap();
        assert_eq!(fs::read_to_string(sync.file()).unwrap(), "{\"saved\":true}\n");
        let names: Vec<_> = fs::read_dir(sync.file().parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("page.json")]);
    }

    #[test]
    fn missing_file_is_an_error() {
        let (_dir, sync) = setup();
        fs::remove_file(sync.file()).unwrap();
        assert!(matches!(sync.check(), Some(Err(msg)) if msg.starts_with("파일을 읽을 수 없습니다")));
    }

    fn next(rx: &mpsc::Receiver<Change>) -> Option<Change> {
        rx.recv_timeout(Duration::from_secs(5)).ok()
    }

    #[test]
    fn watcher_reports_external_edits_including_rename_saves() {
        let (_dir, sync) = setup();
        sync.load().unwrap();
        let (tx, rx) = mpsc::channel();
        let _watcher = watch(sync.clone(), Duration::from_millis(50), move |c| tx.send(c).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(300)); // let FSEvents start

        // In-place write.
        fs::write(sync.file(), "{\"v\":\"direct\"}\n").unwrap();
        assert_eq!(next(&rx), Some(Ok("{\"v\":\"direct\"}\n".into())));

        // Editor-style save: write a sibling file, then rename it over page.json.
        let tmp = sync.file().with_file_name("page.json.swp");
        fs::write(&tmp, "{\"v\":\"renamed\"}\n").unwrap();
        fs::rename(&tmp, sync.file()).unwrap();
        assert_eq!(next(&rx), Some(Ok("{\"v\":\"renamed\"}\n".into())));

        // The app's own save produces events but no report.
        sync.save("{\"v\":\"mine\"}\n").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        // Unrelated files in the folder are ignored.
        fs::write(sync.file().with_file_name("other.json"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(rx.try_recv().is_err(), "own write or unrelated file was reported");

        // And a later external edit still comes through.
        fs::write(sync.file(), "{\"v\":\"again\"}\n").unwrap();
        assert_eq!(next(&rx), Some(Ok("{\"v\":\"again\"}\n".into())));
    }
}
