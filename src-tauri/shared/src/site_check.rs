//! Asking the open app to check the exported site with axe-core (MCP `check_site`).
//!
//! axe-core needs a browser that lays the page out, which the MCP server does not have, so the app
//! runs it in its own window. They talk through files in `<project>/.michelangelo/site-check/`:
//! the server writes `request-<id>.json`; the app, watching that folder while the project is open,
//! takes the request (removes the file), runs the check, and writes `result-<id>.json`, which the
//! server reads and removes. A request nobody takes within a few seconds means the app is not open
//! on this project, and the server says so instead of waiting.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::atomic_write;

pub const DIR: &str = ".michelangelo/site-check";

pub fn dir(workspace: &Path) -> PathBuf {
    workspace.join(DIR)
}

fn request_file(workspace: &Path, id: &str) -> PathBuf {
    dir(workspace).join(format!("request-{id}.json"))
}

fn result_file(workspace: &Path, id: &str) -> PathBuf {
    dir(workspace).join(format!("result-{id}.json"))
}

fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{nanos:x}-{}", std::process::id())
}

/// Server side: asks the app and waits for its answer. `pickup` is how long the app may take to
/// notice the request; `timeout` how long the whole check may take.
pub fn ask(workspace: &Path, args: &Value, pickup: Duration, timeout: Duration) -> Result<Value, String> {
    fs::create_dir_all(dir(workspace)).map_err(|e| format!("요청 폴더를 만들 수 없습니다: {e}"))?;
    let id = new_id();
    let request = request_file(workspace, &id);
    // The request carries the tool's arguments; `kind` says which job (the site check when left out).
    let mut body = args.as_object().cloned().map(Value::Object).unwrap_or_else(|| json!({}));
    body["id"] = json!(id);
    atomic_write(&request, &body.to_string()).map_err(|e| format!("요청을 쓸 수 없습니다: {e}"))?;
    let result = result_file(workspace, &id);
    let started = Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(&result) {
            let _ = fs::remove_file(&result);
            let value: Value = serde_json::from_str(&text).map_err(|e| format!("앱의 답을 읽을 수 없습니다: {e}"))?;
            return match value.get("error").and_then(Value::as_str) {
                Some(e) => Err(format!("앱에서 점검하지 못했습니다: {e}")),
                None => Ok(value),
            };
        }
        let waited = started.elapsed();
        if waited > pickup && request.exists() {
            let _ = fs::remove_file(&request);
            return Err(format!(
                "Michelangelo 앱이 이 프로젝트({})를 열고 있지 않아 점검하지 못했습니다. check_site는 앱 창 안의 브라우저로 axe-core를 돌리므로, 앱에서 이 폴더를 연 뒤 다시 부르세요. 앱 없이 쓸 수 있는 것은 check_accessibility입니다.",
                workspace.display()
            ));
        }
        if waited > timeout {
            let _ = fs::remove_file(&request);
            return Err(format!("앱이 {}초 안에 점검을 끝내지 못했습니다. timeoutSeconds를 늘려 다시 부르세요.", timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// App side: takes every waiting request (removing its file) and returns them.
pub fn take_requests(workspace: &Path) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(dir(workspace)) else { return vec![] };
    let mut out = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("request-") && name.ends_with(".json")) {
            continue;
        }
        let path = e.path();
        let text = fs::read_to_string(&path);
        // Whoever removes the file owns the request.
        if fs::remove_file(&path).is_err() {
            continue;
        }
        if let Some(v) = text.ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| v.get("id").is_some_and(Value::is_string)) {
            out.push(v);
        }
    }
    out
}

/// App side: writes the answer to a request, and clears answers nobody read for ten minutes.
pub fn answer(workspace: &Path, id: &str, result: &str) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("요청 id가 올바르지 않습니다".into());
    }
    if let Ok(entries) = fs::read_dir(dir(workspace)) {
        for e in entries.filter_map(Result::ok) {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(600));
            if old && e.file_name().to_string_lossy().starts_with("result-") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    atomic_write(&result_file(workspace, id), result).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_and_waits_for_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().to_path_buf();
        // Nobody takes the request: the server stops after the pickup time and cleans up.
        let err = ask(&ws, &json!({}), Duration::from_millis(200), Duration::from_secs(5)).unwrap_err();
        assert!(err.contains("열고 있지 않아"), "{err}");
        assert!(take_requests(&ws).is_empty());
        // An app answers.
        let app_ws = ws.clone();
        let app = std::thread::spawn(move || loop {
            let got = take_requests(&app_ws);
            if let Some(r) = got.first() {
                let id = r["id"].as_str().unwrap().to_string();
                answer(&app_ws, &id, &json!({ "page": r["page"], "violations": [] }).to_string()).unwrap();
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        });
        let ok = ask(&ws, &json!({ "page": "home" }), Duration::from_secs(5), Duration::from_secs(5)).unwrap();
        app.join().unwrap();
        assert_eq!(ok, json!({ "page": "home", "violations": [] }));
        assert_eq!(fs::read_dir(dir(&ws)).unwrap().count(), 0, "no files are left behind");
        assert!(answer(&ws, "../x", "{}").is_err());
    }
}
