//! Michelangelo desktop shell: the workspace folder, file sync with the editor, menus, and dialogs.

pub mod sync;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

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
}

#[derive(Clone, Serialize)]
struct ChangedPayload {
    text: String,
}

#[derive(Clone, Serialize)]
struct ErrorPayload {
    errors: Vec<String>,
}

/// The design file's text; the editor parses and validates it.
#[tauri::command]
fn design_load(ws: State<Workspace>) -> Result<String, String> {
    eprintln!("[michelangelo] editor loaded the design {:.0?} after launch", STARTED.get().map(|t| t.elapsed()).unwrap_or_default());
    ws.sync.load().map_err(|e| format!("파일을 읽을 수 없습니다: {e}"))
}

/// Saves text the editor has validated and formatted.
#[tauri::command]
fn design_save(ws: State<Workspace>, text: String) -> Result<(), String> {
    ws.sync.save(&text).map_err(|e| format!("파일을 저장할 수 없습니다: {e}"))
}

#[derive(Serialize)]
struct ExportResult {
    path: Option<String>,
}

#[tauri::command]
async fn design_export(app: AppHandle, html: String) -> Result<ExportResult, String> {
    let dir = app.state::<Workspace>().dir.clone();
    let mut dialog = app.dialog().file().set_directory(&dir).set_file_name("site.html").add_filter("HTML", &["html"]);
    if let Some(win) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&win);
    }
    let Some(picked) = dialog.blocking_save_file() else { return Ok(ExportResult { path: None }) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, html).map_err(|e| format!("내보내지 못했습니다: {e}"))?;
    Ok(ExportResult { path: Some(path.to_string_lossy().into_owned()) })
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
pub fn mcp_commands(workspace: &Path, binary: &Path) -> (String, String) {
    let env = format!("--env MICHELANGELO_DIR={}", quote(&workspace.to_string_lossy()));
    let bin = quote(&binary.to_string_lossy());
    (format!("claude mcp add --scope user michelangelo {env} -- {bin}"), format!("codex mcp add michelangelo {env} -- {bin}"))
}

fn show_mcp_setup(app: &AppHandle) {
    let dir = app.state::<Workspace>().dir.clone();
    let (claude, codex) = mcp_commands(&dir, &mcp_binary());
    let (copy_claude, copy_codex) = ("Claude Code 명령 복사", "Codex 명령 복사");
    let detail = format!(
        "터미널에서 아래 명령을 한 번 실행하면 Claude Code나 Codex가 MCP로 이 작업 폴더의 디자인을 읽고 고칠 수 있습니다. 바뀐 내용은 열려 있는 앱에 바로 보입니다.\n\nClaude Code:\n{claude}\n\nCodex:\n{codex}"
    );
    let handle = app.clone();
    let mut dialog = app
        .dialog()
        .message(detail)
        .title("Claude·Codex에서 Michelangelo 사용하기")
        .buttons(MessageDialogButtons::YesNoCancelCustom(copy_claude.into(), copy_codex.into(), "닫기".into()));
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
    let app_menu = SubmenuBuilder::new(app, "Michelangelo")
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let file = SubmenuBuilder::new(app, "파일")
        .item(&MenuItemBuilder::with_id("reveal", "Finder에서 작업 폴더 보기").accelerator("CmdOrCtrl+Shift+R").build(app)?)
        .item(&MenuItemBuilder::with_id("mcp", "Claude·Codex 연결 (MCP)…").build(app)?)
        .separator()
        .close_window()
        .build()?;
    let edit = SubmenuBuilder::new(app, "편집").undo().redo().separator().cut().copy().paste().select_all().build()?;
    let window = SubmenuBuilder::new(app, "윈도우").minimize().maximize().separator().fullscreen().build()?;
    let menu = MenuBuilder::new(app).items(&[&app_menu, &file, &edit, &window]).build()?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| match event.id().as_ref() {
        "reveal" => {
            let file = app.state::<Workspace>().sync.file().to_path_buf();
            let _ = app.opener().reveal_item_in_dir(file);
        }
        "mcp" => show_mcp_setup(app),
        _ => {}
    });
    Ok(())
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Michelangelo")
        .inner_size(1500.0, 900.0)
        .min_inner_size(900.0, 600.0)
        .background_color(tauri::window::Color(0x1e, 0x1e, 0x1e, 0xff))
        // Only the app itself is ever shown: links never navigate the window or open new ones.
        .on_navigation(|url| matches!(url.scheme(), "tauri") || url.host_str() == Some("tauri.localhost") || url.host_str() == Some("localhost"))
        .on_new_window(|_url, _features| NewWindowResponse::Deny);
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(14.0, 13.0));
    builder.build()?;
    Ok(())
}

pub fn run() {
    STARTED.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![design_load, design_save, design_export])
        .setup(|app| {
            let dir = michelangelo_shared::workspace_dir();
            michelangelo_shared::seed_app(&dir)?;
            let sync = Arc::new(DesignSync::new(michelangelo_shared::design_file(&dir)));
            // Remember what is on disk now, so the watcher does not report the seeding write as an external edit.
            let _ = sync.load();
            let handle = app.handle().clone();
            let watcher = sync::watch(sync.clone(), Duration::from_millis(50), move |change| {
                let _ = match change {
                    Ok(text) => {
                        eprintln!("[michelangelo] external change ({} bytes) sent to the editor", text.len());
                        handle.emit("design:changed", ChangedPayload { text })
                    }
                    Err(error) => handle.emit("design:error", ErrorPayload { errors: vec![error] }),
                };
            })?;
            eprintln!("[michelangelo] workspace {}", dir.display());
            app.manage(Workspace { dir, sync, _watcher: watcher });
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
    fn mcp_commands_point_at_the_native_binary() {
        let (claude, codex) = mcp_commands(Path::new("/Users/me/My \"Docs\"/Michelangelo"), Path::new("/Applications/Michelangelo.app/Contents/MacOS/michelangelo-mcp"));
        assert_eq!(
            claude,
            r#"claude mcp add --scope user michelangelo --env MICHELANGELO_DIR="/Users/me/My \"Docs\"/Michelangelo" -- "/Applications/Michelangelo.app/Contents/MacOS/michelangelo-mcp""#
        );
        assert!(codex.starts_with("codex mcp add michelangelo --env MICHELANGELO_DIR="));
        assert!(!claude.contains("ELECTRON_RUN_AS_NODE"));
    }
}
