//! Local versions of a design in `design/.history/`, next to page.json, as the 11-22 app kept them:
//! automatic versions (the newest [`KEEP_AUTOMATIC`]) and named ones (kept until deleted). Before a
//! restore the current design is kept as a version first.
//!
//! The 11-22 app's own files could not be read back from the installed app, so the layout is this
//! one: `index.json` lists the versions newest first (`{ id, label, date, automatic, size, hash }`;
//! `id` and `date` are milliseconds since 1970 as text, as the 11-22 history list showed them), and
//! each version is `<id>.json.gz`, the page.json text compressed with gzip, because designs with
//! embedded pictures are large (one is 88 MB). Automatic versions also stop at
//! [`AUTOMATIC_BYTES`] in all, so a large design cannot fill the disk; the newest is always kept.
//! A version identical to the newest one is not stored again.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use michelangelo_core::review::{fnv, History};
use serde_json::{json, Value};

use crate::atomic_write_bytes;

/// The folder, relative to the project.
pub const DIR: &str = "design/.history";
/// How many automatic versions are kept.
pub const KEEP_AUTOMATIC: usize = 8;
/// Automatic versions stop at this many compressed bytes in all (the newest is always kept).
pub const AUTOMATIC_BYTES: u64 = 512 * 1024 * 1024;
/// A new automatic version at most this often.
pub const AUTOMATIC_EVERY: Duration = Duration::from_secs(5 * 60);

/// One writer at a time per process, so two saves never interleave index updates.
static LOCK: Mutex<()> = Mutex::new(());

/// The version store of one project.
pub struct FileHistory {
    dir: PathBuf,
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn bad(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl FileHistory {
    pub fn new(workspace: &Path) -> Self {
        Self { dir: workspace.join(DIR) }
    }

    fn index_file(&self) -> PathBuf {
        self.dir.join("index.json")
    }

    fn entries(&self) -> Vec<Value> {
        let Ok(text) = fs::read_to_string(self.index_file()) else { return vec![] };
        serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("versions").and_then(Value::as_array).cloned()).unwrap_or_default()
    }

    fn write_entries(&self, entries: &[Value]) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&json!({ "version": 1, "versions": entries })).unwrap_or_default();
        atomic_write_bytes(&self.index_file(), text.as_bytes())
    }

    fn file_of(&self, id: &str) -> Result<PathBuf, String> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(format!("버전 id가 올바르지 않습니다: {id}"));
        }
        Ok(self.dir.join(format!("{id}.json.gz")))
    }

    /// Keeps `text` as a version. Returns the new entry, or the newest one when it holds the same text.
    pub fn store(&self, text: &str, label: &str, automatic: bool) -> io::Result<Value> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        fs::create_dir_all(&self.dir)?;
        let hash = fnv(text);
        let mut entries = self.entries();
        if let Some(newest) = entries.first() {
            if newest.get("hash").and_then(Value::as_str) == Some(hash.as_str()) && (automatic || newest.get("label").and_then(Value::as_str) == Some(label)) {
                return Ok(newest.clone());
            }
        }
        let mut id = now_ms();
        while entries.iter().any(|e| e.get("id").and_then(Value::as_str) == Some(id.to_string().as_str())) {
            id += 1;
        }
        let id = id.to_string();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(text.as_bytes())?;
        let bytes = gz.finish()?;
        atomic_write_bytes(&self.file_of(&id).map_err(io::Error::other)?, &bytes)?;
        let label = if label.trim().is_empty() {
            if automatic {
                "자동 저장"
            } else {
                "이름 없는 버전"
            }
        } else {
            label.trim()
        };
        let entry = json!({ "id": id, "label": label, "date": id, "automatic": automatic, "size": bytes.len(), "hash": hash });
        entries.insert(0, entry.clone());
        let removed = prune(&mut entries);
        self.write_entries(&entries)?;
        for gone in removed {
            if let Ok(f) = self.file_of(&gone) {
                let _ = fs::remove_file(f);
            }
        }
        Ok(entry)
    }

    /// Keeps an automatic version when the newest version is older than [`AUTOMATIC_EVERY`].
    pub fn checkpoint(&self, text: &str, label: &str) -> io::Result<Option<Value>> {
        // Any version counts: one saved by name a moment ago is the state before this change too.
        let newest = self.entries().into_iter().next();
        let at = newest.as_ref().and_then(|e| e.get("date")).and_then(Value::as_str).and_then(|d| d.parse::<u128>().ok());
        if at.is_some_and(|t| now_ms().saturating_sub(t) < AUTOMATIC_EVERY.as_millis()) {
            return Ok(None);
        }
        self.store(text, label, true).map(Some)
    }

    /// The text of a version.
    pub fn text(&self, id: &str) -> Result<String, String> {
        if !self.entries().iter().any(|e| e.get("id").and_then(Value::as_str) == Some(id)) {
            return Err(format!("버전 \"{id}\"이 없습니다"));
        }
        let bytes = fs::read(self.file_of(id)?).map_err(|e| format!("버전을 읽을 수 없습니다: {e}"))?;
        let mut text = String::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).map_err(|e| format!("버전 파일이 손상되었습니다: {e}"))?;
        Ok(text)
    }

    /// Deletes a version.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.entries();
        let before = entries.len();
        entries.retain(|e| e.get("id").and_then(Value::as_str) != Some(id));
        if entries.len() == before {
            return Err(format!("버전 \"{id}\"이 없습니다"));
        }
        self.write_entries(&entries).map_err(bad)?;
        let _ = fs::remove_file(self.file_of(id)?);
        Ok(())
    }

    /// Renames a version; a renamed automatic version becomes a named one, kept until deleted.
    pub fn rename(&self, id: &str, label: &str) -> Result<(), String> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.entries();
        let entry = entries.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(id)).ok_or_else(|| format!("버전 \"{id}\"이 없습니다"))?;
        entry["label"] = json!(label.trim());
        entry["automatic"] = json!(false);
        self.write_entries(&entries).map_err(bad)
    }
}

/// Drops automatic versions past the newest [`KEEP_AUTOMATIC`] and past [`AUTOMATIC_BYTES`]; returns their ids.
fn prune(entries: &mut Vec<Value>) -> Vec<String> {
    let mut kept = 0usize;
    let mut bytes = 0u64;
    let mut removed = Vec::new();
    entries.retain(|e| {
        if e.get("automatic").and_then(Value::as_bool) != Some(true) {
            return true;
        }
        kept += 1;
        bytes += e.get("size").and_then(Value::as_u64).unwrap_or(0);
        let keep = kept == 1 || (kept <= KEEP_AUTOMATIC && bytes <= AUTOMATIC_BYTES);
        if !keep {
            removed.push(e.get("id").and_then(Value::as_str).unwrap_or_default().to_string());
        }
        keep
    });
    removed
}

impl History for FileHistory {
    fn list(&self) -> Result<Vec<Value>, String> {
        Ok(self.entries())
    }

    fn read(&self, id: &str) -> Result<String, String> {
        self.text(id)
    }

    fn save(&self, text: &str, label: &str, automatic: bool) -> Result<Value, String> {
        self.store(text, label, automatic).map_err(|e| format!("버전을 저장하지 못했습니다: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_dedupe_and_retention() {
        let ws = tempfile::tempdir().unwrap();
        let h = FileHistory::new(ws.path());
        let first = h.store("{\"a\":1}\n", "", true).unwrap();
        assert_eq!(first["label"], "자동 저장");
        // The same text is not stored twice.
        assert_eq!(h.store("{\"a\":1}\n", "", true).unwrap()["id"], first["id"]);
        let named = h.store("{\"a\":2}\n", "시안", false).unwrap();
        assert_eq!(h.text(named["id"].as_str().unwrap()).unwrap(), "{\"a\":2}\n");
        for i in 0..10 {
            h.store(&format!("{{\"n\":{i}}}\n"), "", true).unwrap();
        }
        let list = h.list().unwrap();
        assert_eq!(list.iter().filter(|e| e["automatic"] == true).count(), KEEP_AUTOMATIC);
        assert!(list.iter().any(|e| e["label"] == "시안"), "named versions stay");
        let files = fs::read_dir(ws.path().join(DIR)).unwrap().count();
        assert_eq!(files, KEEP_AUTOMATIC + 1 + 1, "one file per version and the index");
        // A checkpoint right after an automatic version waits.
        assert!(h.checkpoint("{\"b\":1}\n", "자동 저장").unwrap().is_none());
        h.rename(named["id"].as_str().unwrap(), "최종").unwrap();
        h.delete(named["id"].as_str().unwrap()).unwrap();
        assert!(h.text(named["id"].as_str().unwrap()).is_err());
        assert!(h.file_of("../x").is_err());
    }

    #[test]
    fn size_limit_keeps_the_newest() {
        let mut entries: Vec<Value> = (0..3).map(|i| json!({ "id": i.to_string(), "automatic": true, "size": AUTOMATIC_BYTES })).collect();
        assert_eq!(prune(&mut entries), ["1", "2"]);
        assert_eq!(entries.len(), 1);
    }
}
