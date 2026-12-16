//! Michelangelo desktop shell: the workspace folder, file sync with the editor, menus, and dialogs.

pub mod site;
pub mod sync;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use michelangelo_shared::history::FileHistory;
use michelangelo_shared::recent::{base64, folder_name, thumbnail_file, Recents};
use serde::Serialize;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::webview::{NewWindowResponse, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, Manager, State, TitleBarStyle, WebviewUrl};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};
use tauri_plugin_opener::OpenerExt;

use sync::DesignSync;

static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

struct Workspace {
    dir: PathBuf,
    sync: Arc<DesignSync>,
    _watcher: notify::RecommendedWatcher,
    /// Requests from the MCP server's `check_site`.
    _site_watcher: Option<notify::RecommendedWatcher>,
}

/// The open workspace. `None` while the start screen is shown.
#[derive(Default)]
struct Current(Mutex<Option<Arc<Workspace>>>);

impl Current {
    fn get(&self) -> Result<Arc<Workspace>, String> {
        self.0.lock().unwrap().clone().ok_or_else(|| "열린 디자인이 없습니다".to_string())
    }

    /// The open workspace's folder, else the Documents folder (where dialogs start).
    fn dir(&self) -> PathBuf {
        self.0.lock().unwrap().as_ref().map(|w| w.dir.clone()).unwrap_or_else(michelangelo_shared::documents_dir)
    }
}

/// Opens `dir` (seeding it if needed), starts watching its design file, and puts it at the top of 최근 항목.
fn open_workspace(app: &AppHandle, dir: PathBuf, name: Option<&str>) -> Result<(), String> {
    michelangelo_shared::seed_app(&dir).map_err(|e| format!("작업 폴더를 열 수 없습니다: {e}"))?;
    let sync = Arc::new(DesignSync::new(michelangelo_shared::design_file(&dir)));
    // Remember what is on disk now, so the watcher does not report the seeding write as an external edit.
    if let Ok(text) = sync.load() {
        keep_version(&dir, text, "열었을 때");
    }
    let handle = app.clone();
    let watcher = sync::watch(sync.clone(), Duration::from_millis(50), move |change| {
        let _ = match change {
            Ok(text) => {
                eprintln!("[michelangelo] external change ({} bytes) sent to the editor", text.len());
                // The editor gets the checked document, or the problems, already parsed by the Rust core.
                match parsed_json(&text).and_then(|json| serde_json::value::RawValue::from_string(json).map_err(|e| e.to_string())) {
                    Ok(payload) => handle.emit("design:changed", payload),
                    Err(error) => handle.emit("design:error", ErrorPayload { errors: vec![error] }),
                }
            }
            Err(error) => handle.emit("design:error", ErrorPayload { errors: vec![error] }),
        };
    })
    .map_err(|e| format!("파일 변경을 감시할 수 없습니다: {e}"))?;
    eprintln!("[michelangelo] workspace {}", dir.display());
    if let Err(e) = Recents::default_list().touch(&dir, name) {
        eprintln!("[michelangelo] could not update the recent list: {e}");
    }
    // Replacing the old workspace drops its watcher, which ends its watch thread.
    let site_watcher = site::watch(app, &dir);
    *app.state::<Current>().0.lock().unwrap() = Some(Arc::new(Workspace { dir, sync, _watcher: watcher, _site_watcher: site_watcher }));
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceInfo {
    path: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentInfo {
    path: String,
    name: String,
    opened_at: u64,
    /// Whether the folder still has a design file.
    exists: bool,
    /// Size of the design file in bytes, when it exists.
    size: Option<u64>,
    modified_at: Option<u64>,
    /// The cover picture as a `data:image/jpeg` URL, once the editor has drawn one.
    thumbnail: Option<String>,
}

#[tauri::command]
fn workspace_current(current: State<Current>) -> Option<WorkspaceInfo> {
    let ws = current.get().ok()?;
    let name = Recents::default_list().list().into_iter().find(|r| r.path == ws.dir).map(|r| r.name).unwrap_or_else(|| folder_name(&ws.dir));
    Some(WorkspaceInfo { path: ws.dir.to_string_lossy().into_owned(), name })
}

#[tauri::command]
fn workspace_recents() -> Vec<RecentInfo> {
    Recents::default_list()
        .list()
        .into_iter()
        .map(|r| {
            let meta = std::fs::metadata(michelangelo_shared::design_file(&r.path)).ok();
            let modified_at =
                meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
            let thumbnail = std::fs::read(thumbnail_file(&r.path)).ok().map(|b| format!("data:image/jpeg;base64,{}", base64(&b)));
            RecentInfo {
                path: r.path.to_string_lossy().into_owned(),
                name: r.name,
                opened_at: r.opened_at,
                exists: meta.is_some(),
                size: meta.map(|m| m.len()),
                modified_at,
                thumbnail,
            }
        })
        .collect()
}

#[tauri::command]
fn workspace_open(app: AppHandle, path: String) -> Result<(), String> {
    let dir = PathBuf::from(path);
    if !dir.is_dir() {
        return Err("폴더를 찾을 수 없습니다. 옮겨졌거나 지워졌을 수 있습니다.".into());
    }
    open_workspace(&app, dir, None)
}

/// Asks for a folder and opens it. `false` when the person cancels.
#[tauri::command]
async fn workspace_choose(app: AppHandle) -> Result<bool, String> {
    let mut dialog = app.dialog().file().set_directory(app.state::<Current>().dir()).set_title("디자인 폴더 열기");
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_pick_folder() else { return Ok(false) };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    open_workspace(&app, dir, None)?;
    Ok(true)
}

/// Asks where to put a new design, makes that folder from `template`, and opens it. `false` when the person cancels.
#[tauri::command]
async fn workspace_create(app: AppHandle, template: String) -> Result<bool, String> {
    let mut dialog = app.dialog().file().set_directory(michelangelo_shared::documents_dir()).set_file_name("제목 없는 디자인").set_title("새 디자인 만들기");
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_save_file() else { return Ok(false) };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    michelangelo_shared::create_workspace(&dir, &template).map_err(|e| format!("만들지 못했습니다: {e}"))?;
    open_workspace(&app, dir, None)?;
    Ok(true)
}

/// Stores the open design's cover picture (JPEG bytes as the raw request body) for the start screen.
#[tauri::command]
fn workspace_save_thumbnail(current: State<Current>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("이미지가 없습니다".into()) };
    let file = thumbnail_file(&current.get()?.dir);
    std::fs::create_dir_all(file.parent().expect("thumbnails dir")).map_err(|e| e.to_string())?;
    michelangelo_shared::atomic_write_bytes(&file, data).map_err(|e| e.to_string())
}

/// Whether the app was started with `MICHELANGELO_BENCH=1`, which runs the scripted benchmark in perf.ts.
#[tauri::command]
fn perf_bench() -> bool {
    std::env::var_os("MICHELANGELO_BENCH").is_some_and(|v| !v.is_empty() && v != "0")
}

/// `MICHELANGELO_CHECK`, which opens the 점검 panel on a tab when a design loads, for scripted
/// screenshots: `design`, `accessibility`, `writing`, or `text`, optionally with `:reveal` (go to the
/// first finding) or `:preview` (show the automatic fixes).
#[tauri::command]
fn check_on_start() -> Option<String> {
    std::env::var("MICHELANGELO_CHECK").ok().filter(|v| !v.is_empty())
}

/// `MICHELANGELO_OPEN`, which opens the 메모 or 디자인 시스템 panel when a design loads, for scripted
/// screenshots: `notes`, `notes:<note id>`, `system:<tokens|components|unused>[:<id>]`, `layer:<layer id>[:<zoom>]`,
/// `history[:<version id>]`, or `code:<layer id>`.
#[tauri::command]
fn open_on_start() -> Option<String> {
    std::env::var("MICHELANGELO_OPEN").ok().filter(|v| !v.is_empty())
}

/// Appends one line of measurements to perf.log in the app's data folder.
#[tauri::command]
fn perf_log(line: String) -> Result<(), String> {
    use std::io::Write;
    let file = michelangelo_shared::recent::state_dir().join("perf.log");
    std::fs::create_dir_all(file.parent().expect("state dir")).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file).map_err(|e| e.to_string())?;
    writeln!(f, "{}", line.replace('\n', " ")).map_err(|e| e.to_string())
}

/// Closes the open design and goes back to the start screen.
#[tauri::command]
fn workspace_close(current: State<Current>) {
    current.0.lock().unwrap().take();
}

#[tauri::command]
fn workspace_rename(path: String, name: String) -> Result<(), String> {
    Recents::default_list().rename(Path::new(&path), &name).map_err(|e| e.to_string())
}

#[tauri::command]
fn workspace_forget(path: String) -> Result<(), String> {
    Recents::default_list().remove(Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn workspace_reveal(app: AppHandle, path: String) -> Result<(), String> {
    let dir = PathBuf::from(path);
    let file = michelangelo_shared::design_file(&dir);
    app.opener().reveal_item_in_dir(if file.exists() { file } else { dir }).map_err(|e| e.to_string())
}

#[derive(Clone, Serialize)]
struct ErrorPayload {
    errors: Vec<String>,
}

/// Deeply nested designs recurse deeply; core calls run on a thread with room for that.
fn with_stack<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        let handle = std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn_scoped(s, f).map_err(|e| e.to_string())?;
        handle.join().map_err(|_| "내부 오류: 디자인 처리가 멈췄습니다".to_string())
    })
}

/// A design file read by the Rust core, as the JSON the editor receives: `{"doc": …}` for a valid
/// (migrated) document, else `{"errors": […]}`.
fn parsed_json(text: &str) -> Result<String, String> {
    with_stack(|| {
        let parsed = michelangelo_core::parse_doc(text);
        let payload = match parsed.doc {
            Some(doc) => serde_json::json!({ "doc": doc }),
            None => serde_json::json!({ "errors": parsed.errors }),
        };
        michelangelo_core::js::stringify(&payload, 0)
    })
}

/// The design file, read and validated by the Rust core.
#[tauri::command]
fn design_load(current: State<Current>) -> Result<tauri::ipc::Response, String> {
    let ws = current.get()?;
    eprintln!("[michelangelo] editor loaded the design {:.0?} after launch", STARTED.get().map(|t| t.elapsed()).unwrap_or_default());
    let text = ws.sync.load().map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))?;
    Ok(tauri::ipc::Response::new(parsed_json(&text)?))
}

/// Validates the editor's document (compact JSON as the raw request body) and saves it formatted.
/// Returns the problems when it is not valid; nothing is written then.
#[tauri::command]
fn design_save(current: State<Current>, request: tauri::ipc::Request<'_>) -> Result<Vec<String>, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("저장할 내용이 없습니다".into()) };
    let text = std::str::from_utf8(data).map_err(|e| format!("저장할 내용이 UTF-8이 아닙니다: {e}"))?;
    let checked = with_stack(|| {
        let parsed = michelangelo_core::parse_doc(text);
        parsed.doc.map(|doc| michelangelo_core::js::file_text(&doc)).ok_or(parsed.errors)
    })?;
    match checked {
        Ok(formatted) => {
            let ws = current.get()?;
            ws.sync.save(&formatted).map_err(|e| format!("파일을 저장할 수 없습니다: {e}"))?;
            keep_version(&ws.dir, formatted, "자동 저장");
            Ok(vec![])
        }
        Err(errors) => Ok(errors),
    }
}

/// Keeps an automatic version (at most every 5 minutes) on a background thread, so saving a large
/// design never waits for compressing it.
fn keep_version(dir: &Path, text: String, label: &'static str) {
    let history = FileHistory::new(dir);
    let _ = std::thread::Builder::new().name("design-history".into()).spawn(move || {
        if let Err(e) = history.checkpoint(&text, label) {
            eprintln!("[michelangelo] could not keep a version: {e}");
        }
    });
}

fn json_response(value: &serde_json::Value) -> tauri::ipc::Response {
    tauri::ipc::Response::new(michelangelo_core::js::stringify(value, 0))
}

/// 버전 기록: the saved versions, newest first.
#[tauri::command]
async fn design_history_list(current: State<'_, Current>) -> Result<tauri::ipc::Response, String> {
    let list = michelangelo_core::review::History::list(&FileHistory::new(&current.get()?.dir))?;
    Ok(json_response(&serde_json::json!(list)))
}

/// Keeps the design as saved on disk now (the editor saves first) as a version.
#[tauri::command]
async fn design_history_save(current: State<'_, Current>, label: String, automatic: Option<bool>) -> Result<serde_json::Value, String> {
    let ws = current.get()?;
    let text = std::fs::read_to_string(ws.sync.file()).map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))?;
    FileHistory::new(&ws.dir).store(&text, &label, automatic.unwrap_or(false)).map_err(|e| format!("버전을 저장하지 못했습니다: {e}"))
}

/// A version as the editor reads a design: `{"doc": …}` or `{"errors": […]}`.
#[tauri::command]
async fn design_history_read(current: State<'_, Current>, id: String) -> Result<tauri::ipc::Response, String> {
    let text = FileHistory::new(&current.get()?.dir).text(&id)?;
    Ok(tauri::ipc::Response::new(parsed_json(&text)?))
}

#[tauri::command]
async fn design_history_delete(current: State<'_, Current>, id: String) -> Result<(), String> {
    FileHistory::new(&current.get()?.dir).delete(&id)
}

#[tauri::command]
async fn design_history_rename(current: State<'_, Current>, id: String, label: String) -> Result<(), String> {
    FileHistory::new(&current.get()?.dir).rename(&id, &label)
}

/// A version or the design on disk (`current`), read by the Rust core.
fn version_doc(ws: &Workspace, id: &str) -> Result<serde_json::Value, String> {
    let text = if id == "current" {
        std::fs::read_to_string(ws.sync.file()).map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))?
    } else {
        FileHistory::new(&ws.dir).text(id)?
    };
    let parsed = michelangelo_core::parse_doc(&text);
    parsed.doc.ok_or_else(|| format!("버전을 읽을 수 없습니다: {}", parsed.errors.join("\n")))
}

/// What changed from one version to another (`current` is the design on disk), layer by layer.
#[tauri::command]
async fn design_history_compare(current: State<'_, Current>, from: String, to: String, node_id: Option<String>) -> Result<tauri::ipc::Response, String> {
    let ws = current.get()?;
    let report = with_stack(|| -> Result<serde_json::Value, String> {
        let a = version_doc(&ws, &from)?;
        let b = version_doc(&ws, &to)?;
        Ok(michelangelo_core::review::diff::compare(&a, &b, node_id.as_deref(), 300))
    })??;
    Ok(json_response(&report))
}

/// One top-level frame of a version with the components and design values it needs, for the
/// before picture of the compare view.
#[tauri::command]
async fn design_history_frame(current: State<'_, Current>, id: String, frame: String) -> Result<tauri::ipc::Response, String> {
    let ws = current.get()?;
    let mini = with_stack(|| -> Result<serde_json::Value, String> {
        let doc = version_doc(&ws, &id)?;
        let nodes = doc.get("nodes").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        let picked: Vec<serde_json::Value> =
            nodes.into_iter().filter(|n| n.get("id").is_some_and(|x| x == frame.as_str()) || n.get("component").is_some_and(|c| c == true)).collect();
        let mut out = serde_json::json!({ "version": 2, "nodes": picked });
        for k in ["tokens", "theme", "tokenCollections", "modes"] {
            if let Some(v) = doc.get(k) {
                out[k] = v.clone();
            }
        }
        Ok(out)
    })??;
    Ok(json_response(&mini))
}

/// 기록's pixel difference: two PNGs (base64 in `{"before", "after", "threshold"?}` as the raw body)
/// compared by the Rust core; the answer is the side-by-side picture (base64) and what changed.
#[tauri::command]
async fn design_image_diff(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("그림이 없습니다".into()) };
    let v: serde_json::Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let png = |k: &str| {
        v.get(k).and_then(serde_json::Value::as_str).and_then(michelangelo_shared::recent::base64_decode).ok_or_else(|| format!("{k} 그림을 읽을 수 없습니다"))
    };
    let threshold = v.get("threshold").and_then(serde_json::Value::as_f64).unwrap_or(0.1);
    let (picture, summary) = michelangelo_core::review::image::compare_png(&png("before")?, &png("after")?, threshold)?;
    Ok(serde_json::json!({ "png": base64(&picture), "summary": summary }))
}

fn branches_of(current: &Current) -> Result<michelangelo_shared::branches::FileBranches, String> {
    Ok(michelangelo_shared::branches::FileBranches::new(&current.get()?.dir))
}

/// 브랜치: what is open and the branches.
#[tauri::command]
async fn branch_state(current: State<'_, Current>) -> Result<serde_json::Value, String> {
    michelangelo_core::review::branch::Branches::state(&branches_of(&current)?)
}

/// Makes a branch from main (the editor saves first) and opens it.
#[tauri::command]
async fn branch_create(current: State<'_, Current>, name: String, by: String) -> Result<serde_json::Value, String> {
    michelangelo_core::review::branch::Branches::create(&branches_of(&current)?, name.trim(), &by)
}

#[tauri::command]
async fn branch_switch(current: State<'_, Current>, id: String) -> Result<String, String> {
    michelangelo_core::review::branch::Branches::switch(&branches_of(&current)?, &id)
}

/// Merges a branch into main, or brings main's changes into it (`update`): `{"id", "resolve"?, "dryRun"?, "by"?}`.
#[tauri::command]
async fn branch_merge(current: State<'_, Current>, args: serde_json::Value, update: bool) -> Result<String, String> {
    let b = branches_of(&current)?;
    with_stack(move || michelangelo_core::review::flow::merge_branch(&b, &args, update))?
}

#[tauri::command]
async fn branch_remove(current: State<'_, Current>, id: String, delete: bool) -> Result<(), String> {
    branches_of(&current)?.remove(&id, delete)
}

/// The open project's `design/check-rules.json`, when it has one.
fn check_rules(current: &Current) -> Option<String> {
    let dir = current.get().ok()?.dir.clone();
    std::fs::read_to_string(dir.join(michelangelo_core::check::RULES_FILE)).ok()
}

type CheckRequest = (serde_json::Value, Vec<michelangelo_core::check::Kind>, Option<Vec<String>>);

/// What a check request asks for: the editor's document, which kinds (all when left out), and which findings to fix.
fn check_request(request: &tauri::ipc::Request<'_>) -> Result<CheckRequest, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("점검할 디자인이 없습니다".into()) };
    let text = std::str::from_utf8(data).map_err(|e| format!("점검 요청이 UTF-8이 아닙니다: {e}"))?;
    let mut value = michelangelo_core::validate::parse_json(text)?;
    let kinds = match value.get("kinds").and_then(serde_json::Value::as_array) {
        Some(list) => list.iter().filter_map(serde_json::Value::as_str).filter_map(michelangelo_core::check::Kind::parse).collect(),
        None => michelangelo_core::check::Kind::ALL.to_vec(),
    };
    let keys = value.get("keys").and_then(serde_json::Value::as_array).map(|l| l.iter().filter_map(serde_json::Value::as_str).map(String::from).collect());
    Ok((value.get_mut("doc").map(serde_json::Value::take).unwrap_or_default(), kinds, keys))
}

/// 점검: runs the design, accessibility, and writing checks of the Rust core on the editor's document
/// (`{"doc", "kinds"}` as the raw request body) with the project's rules file.
#[tauri::command]
async fn design_check(current: State<'_, Current>, request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let (doc, kinds, _) = check_request(&request)?;
    let rules = check_rules(&current);
    let json = with_stack(|| michelangelo_core::js::stringify(&michelangelo_core::check::run_checks(&doc, &kinds, rules.as_deref(), None, None), 0))?;
    Ok(tauri::ipc::Response::new(json))
}

/// Applies check fixes to the editor's document (`{"doc", "kinds", "keys"?}`) and returns
/// `{"doc", "applied"}`; the editor commits the document, so the change can be undone there.
#[tauri::command]
async fn design_fix(current: State<'_, Current>, request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let (doc, kinds, keys) = check_request(&request)?;
    let rules = check_rules(&current);
    let json = with_stack(|| michelangelo_core::js::stringify(&michelangelo_core::check::fix_doc(&doc, &kinds, rules.as_deref(), keys.as_deref()), 0))?;
    Ok(tauri::ipc::Response::new(json))
}

/// 디자인 시스템 and 메모 panels: usages, unused tokens and components, token renaming, the token
/// palette, and component specs (`{"doc", "op", …}` as the raw request body; see `library::run`).
#[tauri::command]
async fn design_library(current: State<'_, Current>, request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("요청이 없습니다".into()) };
    let text = std::str::from_utf8(data).map_err(|e| format!("요청이 UTF-8이 아닙니다: {e}"))?;
    let mut value = michelangelo_core::validate::parse_json(text)?;
    if let (Some(rules), Some(map)) = (check_rules(&current), value.as_object_mut()) {
        map.insert("rules".into(), serde_json::Value::String(rules));
    }
    let json = with_stack(|| {
        let op = value.get("op").and_then(serde_json::Value::as_str).unwrap_or_default();
        michelangelo_core::library::run(&value["doc"], op, &value).map(|v| michelangelo_core::js::stringify(&v, 0))
    })??;
    Ok(tauri::ipc::Response::new(json))
}

/// Source files a code component can be read from.
const SOURCE_EXTENSIONS: [&str; 6] = ["tsx", "ts", "jsx", "js", "vue", "svelte"];

#[derive(serde::Serialize)]
struct SourceFile {
    /// Relative to the project when the file is inside it.
    path: String,
    text: String,
}

/// Reads a code component's source: `path` relative to the open project, or absolute. Only source
/// files (by extension) up to 2 MB are read.
fn read_source(dir: &Path, path: &str) -> Result<SourceFile, String> {
    let full = if Path::new(path).is_absolute() { PathBuf::from(path) } else { dir.join(path) };
    let ext = full.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !SOURCE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!("{path}: 코드 파일(.tsx, .ts, .jsx, .js, .vue, .svelte)만 읽습니다"));
    }
    let size = std::fs::metadata(&full).map_err(|e| format!("{path}: {e}"))?.len();
    if size > 2 * 1024 * 1024 {
        return Err(format!("{path}: 파일이 너무 큽니다"));
    }
    let text = std::fs::read_to_string(&full).map_err(|e| format!("{path}: {e}"))?;
    let shown = full.strip_prefix(dir).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| full.to_string_lossy().into_owned());
    Ok(SourceFile { path: shown, text })
}

/// Reads the source file a code connection names (`code.source`).
#[tauri::command]
fn code_source_read(current: State<Current>, path: String) -> Result<SourceFile, String> {
    read_source(&current.dir(), &path)
}

/// Asks for a code component's source file and reads it; `None` when the person cancels.
#[tauri::command]
async fn code_source_pick(app: AppHandle) -> Result<Option<SourceFile>, String> {
    let dir = app.state::<Current>().dir();
    let mut dialog = app.dialog().file().set_directory(&dir).set_title("코드 컴포넌트 파일 고르기").add_filter("코드", &SOURCE_EXTENSIONS);
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    read_source(&dir, &path.to_string_lossy()).map(Some)
}

#[derive(serde::Deserialize)]
struct CodeFile {
    path: String,
    text: String,
}

/// Asks for a folder and writes generated code files into it (plain names only); `None` when the person cancels.
#[tauri::command]
async fn code_files_save(app: AppHandle, files: Vec<CodeFile>) -> Result<Option<String>, String> {
    let dir = app.state::<Current>().dir();
    let mut dialog = app.dialog().file().set_directory(&dir).set_title("코드 파일을 저장할 폴더");
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_pick_folder() else { return Ok(None) };
    let folder = picked.into_path().map_err(|e| e.to_string())?;
    for f in &files {
        if f.path.is_empty() || f.path.contains(['/', '\\']) || f.path.starts_with('.') {
            return Err(format!("{}: 파일 이름이 올바르지 않습니다", f.path));
        }
    }
    for f in &files {
        std::fs::write(folder.join(&f.path), &f.text).map_err(|e| format!("{}: {e}", f.path))?;
    }
    Ok(Some(folder.to_string_lossy().into_owned()))
}

/// The editor's answer to a `check_site` request (`{"id", "report"}` or `{"id", "error"}` as the raw
/// request body), written where the MCP server waits for it.
#[tauri::command]
fn site_check_done(current: State<Current>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("답이 없습니다".into()) };
    let value: serde_json::Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let id = value.get("id").and_then(serde_json::Value::as_str).unwrap_or_default();
    let body = match value.get("error") {
        Some(e) => serde_json::json!({ "error": e }),
        None => value.get("report").cloned().unwrap_or_default(),
    };
    eprintln!("[michelangelo] site check {id} answered: {}", body.get("summary").or(body.get("error")).cloned().unwrap_or_default());
    michelangelo_shared::site_check::answer(&current.get()?.dir, id, &body.to_string())
}

/// The `check_site` requests waiting for the open project; taking them removes their files, which
/// tells the MCP server the app has them.
#[tauri::command]
fn site_check_take(current: State<Current>) -> Vec<serde_json::Value> {
    let Ok(ws) = current.get() else { return vec![] };
    let list = michelangelo_shared::site_check::take_requests(&ws.dir);
    for r in &list {
        eprintln!("[michelangelo] site check asked: {r}");
    }
    list
}

/// Asks for a folder to search for other design files; `None` when the person cancels.
#[tauri::command]
async fn choose_folder(app: AppHandle, title: String) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().set_directory(app.state::<Current>().dir().parent().map(Path::to_path_buf).unwrap_or_default()).set_title(title);
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_pick_folder() else { return Ok(None) };
    Ok(Some(picked.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned()))
}

/// Where design files in `folder` (one the person picked) use this design's token or component.
/// Reads only design/page.json files inside that folder, without following symbolic links.
#[tauri::command]
async fn design_external_usages(
    current: State<'_, Current>,
    folder: String,
    token: Option<String>,
    component: Option<String>,
) -> Result<tauri::ipc::Response, String> {
    let ws = current.get()?;
    let ours = std::fs::read_to_string(ws.sync.file()).map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))?;
    let found = michelangelo_shared::designs::find_designs(Path::new(&folder), Some(ws.sync.file()))?;
    let designs: Vec<michelangelo_core::library::external::Design> = found
        .iter()
        .map(|f| michelangelo_core::library::external::Design { file: f.relative.clone(), text: michelangelo_shared::designs::read_design(f) })
        .collect();
    let args = serde_json::json!({ "token": token, "component": component });
    let json = with_stack(|| {
        let doc = michelangelo_core::parse_doc(&ours).doc.ok_or_else(|| "이 디자인 파일이 올바르지 않습니다".to_string())?;
        let query = michelangelo_core::library::usages::Query::from_args(&args)?;
        michelangelo_core::library::external::external_usages(&doc, &query, &designs, 20).map(|v| michelangelo_core::js::stringify(&v, 0))
    })??;
    Ok(tauri::ipc::Response::new(json))
}

/// The exported site for a document, as the preview shows it.
#[tauri::command]
async fn design_export_html(doc: serde_json::Value, start_page: Option<String>, force_modes: Option<bool>) -> Result<String, String> {
    with_stack(|| michelangelo_core::export::export_html_with(&doc, start_page.as_deref(), force_modes.unwrap_or(false)))
}

#[derive(Serialize)]
struct ExportResult {
    path: Option<String>,
}

/// Exports the site to an HTML file the person picks.
#[tauri::command]
async fn design_export(app: AppHandle, doc: serde_json::Value) -> Result<ExportResult, String> {
    let html = with_stack(|| michelangelo_core::export_html(&doc, None))?;
    let dir = app.state::<Current>().dir();
    let mut dialog = app.dialog().file().set_directory(&dir).set_file_name("site.html").add_filter("HTML", &["html"]);
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_save_file() else { return Ok(ExportResult { path: None }) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, html).map_err(|e| format!("내보내지 못했습니다: {e}"))?;
    Ok(ExportResult { path: Some(path.to_string_lossy().into_owned()) })
}

/// Saves a file the editor made (Lottie JSON, video, GIF) where the person picks. The bytes are the raw request
/// body; the suggested name is a percent-encoded `x-file-name` header.
#[tauri::command]
async fn design_export_file(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<ExportResult, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("파일 내용이 없습니다".into()) };
    let name = request
        .headers()
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .filter(|n| !n.is_empty() && !n.contains(['/', '\\']))
        .unwrap_or_else(|| "motion".into());
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
    let dir = app.state::<Current>().dir();
    let mut dialog = app.dialog().file().set_directory(&dir).set_file_name(&name);
    if !ext.is_empty() {
        dialog = dialog.add_filter(ext.to_uppercase(), &[ext.as_str()]);
    }
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_save_file() else { return Ok(ExportResult { path: None }) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, data).map_err(|e| format!("저장하지 못했습니다: {e}"))?;
    Ok(ExportResult { path: Some(path.to_string_lossy().into_owned()) })
}

/// Decodes `%XX` escapes (UTF-8), as written by `encodeURIComponent`.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The bundled MCP server: next to the app binary (Contents/MacOS in the bundle, target/<profile> in dev).
fn mcp_binary() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name(if cfg!(windows) { "michelangelo-mcp.exe" } else { "michelangelo-mcp" })
}

fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Commands that register the bundled MCP server with Claude Code and Codex. It is a native binary, so no Node install is needed.
/// Without a folder the server follows the design the app opened last; with one it always edits that folder.
pub fn mcp_commands(workspace: Option<&Path>, binary: &Path) -> (String, String) {
    let env = workspace.map(|w| format!("--env MICHELANGELO_DIR={} ", quote(&w.to_string_lossy()))).unwrap_or_default();
    let bin = quote(&binary.to_string_lossy());
    (format!("claude mcp add --scope user michelangelo {env}-- {bin}"), format!("codex mcp add michelangelo {env}-- {bin}"))
}

fn show_mcp_setup(app: &AppHandle) {
    let (claude, codex) = mcp_commands(None, &mcp_binary());
    let (copy_claude, copy_codex) = ("Claude Code 명령 복사", "Codex 명령 복사");
    let detail = format!(
        "터미널에서 아래 명령을 한 번 실행하면 Claude Code나 Codex가 MCP로 지금 열린(마지막으로 연) 디자인을 읽고 고칠 수 있습니다. 바뀐 내용은 열려 있는 앱에 바로 보입니다.\n\nClaude Code:\n{claude}\n\nCodex:\n{codex}"
    );
    let handle = app.clone();
    let mut dialog = app.dialog().message(detail).title("Claude·Codex에서 Michelangelo 사용하기").buttons(MessageDialogButtons::YesNoCancelCustom(
        copy_claude.into(),
        copy_codex.into(),
        "닫기".into(),
    ));
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.parent(&win);
    }
    dialog.show_with_result(move |result| {
        let text = match result {
            MessageDialogResult::Yes => Some(claude),
            MessageDialogResult::No => Some(codex),
            MessageDialogResult::Custom(label) if label == copy_claude => Some(claude),
            MessageDialogResult::Custom(label) if label == copy_codex => Some(codex),
            _ => None,
        };
        if let Some(text) = text {
            let _ = handle.clipboard().write_text(text);
        }
    });
}

fn build_menu(app: &AppHandle) -> tauri::Result<()> {
    let app_menu =
        SubmenuBuilder::new(app, "Michelangelo").about(None).separator().services().separator().hide().hide_others().show_all().separator().quit().build()?;
    let file = SubmenuBuilder::new(app, "파일")
        .item(&MenuItemBuilder::with_id("home", "시작 화면 (새로 만들기·최근 항목)").accelerator("CmdOrCtrl+N").build(app)?)
        .item(&MenuItemBuilder::with_id("open", "폴더 열기…").accelerator("CmdOrCtrl+O").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("reveal", "Finder에서 작업 폴더 보기").accelerator("CmdOrCtrl+Shift+R").build(app)?)
        .item(&MenuItemBuilder::with_id("mcp", "Claude·Codex 연결 (MCP)…").build(app)?)
        .separator()
        .close_window()
        .build()?;
    let edit = SubmenuBuilder::new(app, "편집").undo().redo().separator().cut().copy().paste().select_all().build()?;
    let window = SubmenuBuilder::new(app, "윈도우")
        .minimize()
        .maximize()
        .separator()
        .fullscreen()
        .separator()
        .item(&MenuItemBuilder::with_id("perf", "성능 표시").accelerator("CmdOrCtrl+Alt+P").build(app)?)
        .item(&MenuItemBuilder::with_id("inspector", "웹 인스펙터 (Timelines)").accelerator("CmdOrCtrl+Alt+I").build(app)?)
        .build()?;
    let menu = MenuBuilder::new(app).items(&[&app_menu, &file, &edit, &window]).build()?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| match event.id().as_ref() {
        "reveal" => {
            if let Ok(ws) = app.state::<Current>().get() {
                let _ = app.opener().reveal_item_in_dir(ws.sync.file());
            }
        }
        // The editor saves what is pending before it leaves, so these go through the page.
        id @ ("home" | "open") => {
            if app.get_webview_window("main").is_none() {
                let _ = create_window(app);
            }
            let _ = app.emit("workspace:menu", id);
        }
        "mcp" => show_mcp_setup(app),
        "perf" => {
            let _ = app.emit("perf:toggle", ());
        }
        "inspector" => {
            if let Some(win) = app.get_webview_window("main") {
                win.open_devtools();
            }
        }
        _ => {}
    });
    Ok(())
}

/// Only the app itself is ever shown. The preview's iframe loads its page from `srcdoc`, which
/// WebKit reports as a navigation to `about:srcdoc` (and `about:blank` before it); those two stay
/// inside the iframe, so they are allowed. Every other address is refused.
fn allowed_navigation(url: &tauri::Url) -> bool {
    let app = url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost") || url.host_str() == Some("localhost");
    let preview = url.scheme() == "about" && matches!(url.path(), "srcdoc" | "blank");
    app || preview
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Michelangelo")
        .inner_size(1500.0, 900.0)
        .min_inner_size(900.0, 600.0)
        .background_color(tauri::window::Color(0x1e, 0x1e, 0x1e, 0xff))
        // AI agents drive the app through MCP while the person works in another app: the site check,
        // version pictures, and layer navigation run timers in the window, which WebKit would
        // otherwise slow down or stop while the window is hidden behind others (macOS 14+).
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        // Only the app itself is ever shown: links never navigate the window or open new ones.
        .on_navigation(allowed_navigation)
        .on_new_window(|_url, _features| NewWindowResponse::Deny);
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(14.0, 13.0));
    builder.build()?;
    Ok(())
}

pub fn run() {
    STARTED.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Current::default())
        .invoke_handler(tauri::generate_handler![
            design_image_diff,
            branch_state,
            branch_create,
            branch_switch,
            branch_merge,
            branch_remove,
            design_load,
            design_save,
            design_export,
            design_export_html,
            design_export_file,
            design_check,
            design_fix,
            design_library,
            design_external_usages,
            code_source_read,
            code_source_pick,
            code_files_save,
            site_check_done,
            site_check_take,
            choose_folder,
            design_history_list,
            design_history_save,
            design_history_read,
            design_history_delete,
            design_history_rename,
            design_history_compare,
            design_history_frame,
            workspace_current,
            workspace_recents,
            workspace_open,
            workspace_choose,
            workspace_create,
            workspace_close,
            workspace_rename,
            workspace_forget,
            workspace_reveal,
            workspace_save_thumbnail,
            perf_bench,
            perf_log,
            check_on_start,
            open_on_start
        ])
        .setup(|app| {
            // A folder named in the environment opens straight away; otherwise the start screen comes first, as in PowerPoint.
            if let Some(dir) = michelangelo_shared::env_workspace() {
                open_workspace(app.handle(), dir, None)?;
            }
            build_menu(app.handle())?;
            create_window(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Michelangelo")
        .run(|app, event| match event {
            // Like other Mac apps, closing the window keeps the app running ...
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // ... and clicking the Dock icon opens it again.
            tauri::RunEvent::Reopen { has_visible_windows: false, .. } if app.get_webview_window("main").is_none() => {
                let _ = create_window(app);
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_allows_the_app_and_the_preview_only() {
        let ok = ["tauri://localhost/index.html", "http://tauri.localhost/", "http://localhost:1420/", "about:srcdoc", "about:blank"];
        for url in ok {
            assert!(allowed_navigation(&url.parse().unwrap()), "{url}");
        }
        let refused = ["https://example.com/", "about:config", "file:///etc/passwd", "http://localhost.evil.com/", "javascript:alert(1)"];
        for url in refused {
            assert!(!allowed_navigation(&url.parse().unwrap()), "{url}");
        }
    }

    #[test]
    fn mcp_commands_point_at_the_native_binary() {
        let bin = Path::new("/Applications/Michelangelo.app/Contents/MacOS/michelangelo-mcp");
        let (follow, _) = mcp_commands(None, bin);
        assert_eq!(follow, r#"claude mcp add --scope user michelangelo -- "/Applications/Michelangelo.app/Contents/MacOS/michelangelo-mcp""#);
        let (claude, codex) = mcp_commands(Some(Path::new("/Users/me/My \"Docs\"/Michelangelo")), bin);
        assert_eq!(
            claude,
            r#"claude mcp add --scope user michelangelo --env MICHELANGELO_DIR="/Users/me/My \"Docs\"/Michelangelo" -- "/Applications/Michelangelo.app/Contents/MacOS/michelangelo-mcp""#
        );
        assert!(codex.starts_with("codex mcp add michelangelo --env MICHELANGELO_DIR="));
        assert!(!claude.contains("ELECTRON_RUN_AS_NODE"));
    }
}
