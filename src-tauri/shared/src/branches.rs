//! Branches of a design in `design/.branches/`, next to page.json (the merge itself is in
//! `michelangelo_core::review::branch`).
//!
//! Like a git working tree, design/page.json always holds what is open, main or a branch, so the
//! app, the MCP tools, and the checks need nothing new to edit a branch. What is put away waits as
//! gzip text: `main.json.gz` (main while a branch is open), `<id>.json.gz` (a branch while it is not
//! open), and `<id>.base.json.gz` (main as the branch started, for the three-way merge).
//! `index.json` says what is open and lists the branches: `{ id, name, createdAt, createdBy,
//! status: "active" | "merged" | "archived", mergedAt?, mergedBy? }` (times in ms since 1970, as
//! text, like the versions). Before a merge writes main, main is kept as a version (브랜치 병합 전).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use michelangelo_core::review::branch::Branches;
use serde_json::{json, Value};

use crate::history::FileHistory;
use crate::{atomic_write, atomic_write_bytes, design_file};

pub const DIR: &str = "design/.branches";
pub const MAIN: &str = "main";

static LOCK: Mutex<()> = Mutex::new(());

pub struct FileBranches {
    workspace: PathBuf,
    dir: PathBuf,
}

fn now_ms() -> String {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0).to_string()
}

fn gz(text: &str) -> std::io::Result<Vec<u8>> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(text.as_bytes())?;
    e.finish()
}

impl FileBranches {
    pub fn new(workspace: &Path) -> Self {
        Self { workspace: workspace.to_path_buf(), dir: workspace.join(DIR) }
    }

    fn index(&self) -> Value {
        fs::read_to_string(self.dir.join("index.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or_else(|| json!({ "version": 1, "current": MAIN, "branches": [] }))
    }

    fn write_index(&self, v: &Value) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        atomic_write(&self.dir.join("index.json"), &serde_json::to_string_pretty(v).unwrap_or_default()).map_err(|e| e.to_string())
    }

    fn slot(&self, id: &str, base: bool) -> Result<PathBuf, String> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(format!("브랜치 id가 올바르지 않습니다: {id}"));
        }
        Ok(self.dir.join(if base { format!("{id}.base.json.gz") } else { format!("{id}.json.gz") }))
    }

    fn put(&self, id: &str, base: bool, text: &str) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        atomic_write_bytes(&self.slot(id, base)?, &gz(text).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    fn take(&self, id: &str, base: bool) -> Result<String, String> {
        let bytes = fs::read(self.slot(id, base)?).map_err(|e| format!("브랜치 파일을 읽을 수 없습니다 ({id}): {e}"))?;
        let mut text = String::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).map_err(|e| format!("브랜치 파일이 손상되었습니다: {e}"))?;
        Ok(text)
    }

    fn page(&self) -> Result<String, String> {
        fs::read_to_string(design_file(&self.workspace)).map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))
    }

    fn known(&self, idx: &Value, id: &str) -> Result<Value, String> {
        idx["branches"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|b| b["id"] == id)
            .cloned()
            .ok_or_else(|| format!("브랜치 \"{id}\"이 없습니다. list_branches로 확인하세요"))
    }

    /// The text of main or a branch, wherever it is now (page.json when it is open).
    fn text_of(&self, idx: &Value, id: &str) -> Result<String, String> {
        if idx["current"] == id {
            self.page()
        } else {
            self.take(id, false)
        }
    }

    fn set_branch(idx: &mut Value, id: &str, f: impl FnOnce(&mut Value)) {
        if let Some(b) = idx["branches"].as_array_mut().and_then(|l| l.iter_mut().find(|b| b["id"] == id)) {
            f(b);
        }
    }

    pub fn current(&self) -> String {
        self.index()["current"].as_str().unwrap_or(MAIN).to_string()
    }

    /// Archives a merged or abandoned branch, or deletes it with its files.
    pub fn remove(&self, id: &str, delete: bool) -> Result<(), String> {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut idx = self.index();
        self.known(&idx, id)?;
        if idx["current"] == id {
            return Err("열려 있는 브랜치입니다. 먼저 메인으로 바꾸세요".into());
        }
        if delete {
            if let Some(l) = idx["branches"].as_array_mut() {
                l.retain(|b| b["id"] != id);
            }
            let _ = fs::remove_file(self.slot(id, false)?);
            let _ = fs::remove_file(self.slot(id, true)?);
        } else {
            Self::set_branch(&mut idx, id, |b| b["status"] = json!("archived"));
        }
        self.write_index(&idx)
    }
}

impl Branches for FileBranches {
    fn state(&self) -> Result<Value, String> {
        let mut idx = self.index();
        if let Some(o) = idx.as_object_mut() {
            o.remove("version");
        }
        Ok(idx)
    }

    fn create(&self, name: &str, by: &str) -> Result<Value, String> {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut idx = self.index();
        if idx["current"] != MAIN {
            return Err("브랜치는 메인에서 만듭니다. switch_branch({ id: \"main\" })로 먼저 바꾸세요".into());
        }
        let name = if name.is_empty() { "새 브랜치" } else { name };
        let main = self.page()?;
        let mut id = format!("b{}", now_ms());
        while idx["branches"].as_array().into_iter().flatten().any(|b| b["id"] == id.as_str()) {
            id.push('1');
        }
        self.put(&id, true, &main)?;
        self.put(MAIN, false, &main)?;
        let entry = json!({ "id": id, "name": name, "createdAt": now_ms(), "createdBy": by, "status": "active" });
        idx["branches"].as_array_mut().ok_or("브랜치 목록이 손상되었습니다")?.push(entry.clone());
        idx["current"] = json!(id);
        // page.json already holds main's text, which is where the branch starts.
        self.write_index(&idx)?;
        Ok(entry)
    }

    fn switch(&self, id: &str) -> Result<String, String> {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut idx = self.index();
        let current = idx["current"].as_str().unwrap_or(MAIN).to_string();
        if current == id {
            return Ok(format!("이미 {id}이 열려 있습니다"));
        }
        let name = if id == MAIN {
            "메인".to_string()
        } else {
            let b = self.known(&idx, id)?;
            if b["status"] != "active" {
                return Err(format!("브랜치 {id}은 {}되어 열 수 없습니다", if b["status"] == "merged" { "병합" } else { "보관" }));
            }
            b["name"].as_str().unwrap_or(id).to_string()
        };
        let target = self.take(id, false)?;
        self.put(&current, false, &self.page()?)?;
        atomic_write(&design_file(&self.workspace), &target).map_err(|e| e.to_string())?;
        idx["current"] = json!(id);
        self.write_index(&idx)?;
        Ok(format!("{name}({id})을 열었습니다"))
    }

    fn texts(&self, id: &str) -> Result<(String, String, String), String> {
        let idx = self.index();
        let b = self.known(&idx, id)?;
        if b["status"] != "active" {
            return Err(format!("브랜치 {id}은 이미 {}되었습니다", if b["status"] == "merged" { "병합" } else { "보관" }));
        }
        Ok((self.take(id, true)?, self.text_of(&idx, MAIN)?, self.text_of(&idx, id)?))
    }

    fn finish_merge(&self, id: &str, merged: &str, by: &str) -> Result<(), String> {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut idx = self.index();
        let main_before = self.text_of(&idx, MAIN)?;
        FileHistory::new(&self.workspace)
            .store(&main_before, "브랜치 병합 전", false)
            .map_err(|e| format!("메인을 버전으로 남기지 못해 병합하지 않았습니다: {e}"))?;
        if idx["current"] == id {
            self.put(id, false, &self.page()?)?;
        }
        atomic_write(&design_file(&self.workspace), merged).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(self.slot(MAIN, false)?);
        idx["current"] = json!(MAIN);
        let at = now_ms();
        Self::set_branch(&mut idx, id, |b| {
            b["status"] = json!("merged");
            b["mergedAt"] = json!(at);
            b["mergedBy"] = json!(by);
        });
        self.write_index(&idx)
    }

    fn finish_update(&self, id: &str, branch: &str, base: &str) -> Result<(), String> {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let idx = self.index();
        if idx["current"] == id {
            atomic_write(&design_file(&self.workspace), branch).map_err(|e| e.to_string())?;
        } else {
            self.put(id, false, branch)?;
        }
        self.put(id, true, base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use michelangelo_core::review::branch::merge;

    #[test]
    fn create_switch_and_merge() {
        let ws = tempfile::tempdir().unwrap();
        fs::create_dir_all(ws.path().join("design")).unwrap();
        let file = design_file(ws.path());
        fs::write(&file, r#"{"version":2,"nodes":[{"id":"a","name":"A"}]}"#).unwrap();
        let b = FileBranches::new(ws.path());
        let e = b.create("시안 B", "디자이너").unwrap();
        let id = e["id"].as_str().unwrap().to_string();
        assert_eq!(b.current(), id);
        fs::write(&file, r#"{"version":2,"nodes":[{"id":"a","name":"A"},{"id":"n","name":"N"}]}"#).unwrap();
        b.switch(MAIN).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"version":2,"nodes":[{"id":"a","name":"A"}]}"#);
        fs::write(&file, r#"{"version":2,"nodes":[{"id":"a","name":"A2"}]}"#).unwrap();
        let (base, main, branch) = b.texts(&id).unwrap();
        let p = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        let m = merge(&p(&base), &p(&main), &p(&branch), &|_| None);
        assert!(m.unresolved.is_empty());
        b.finish_merge(&id, &m.doc.to_string(), "리드").unwrap();
        assert_eq!(p(&fs::read_to_string(&file).unwrap())["nodes"], json!([{ "id": "a", "name": "A2" }, { "id": "n", "name": "N" }]));
        assert_eq!(b.state().unwrap()["branches"][0]["status"], "merged");
        assert!(b.switch(&id).is_err());
        let versions = michelangelo_core::review::History::list(&FileHistory::new(ws.path())).unwrap();
        assert_eq!(versions[0]["label"], "브랜치 병합 전");
    }
}
