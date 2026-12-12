//! Workspace layout shared by the Michelangelo app and its MCP server: where the folder is,
//! the bundled templates, seeding, and atomic writes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub mod branches;
pub mod designs;
pub mod history;
pub mod recent;
pub mod site_check;

/// The design format guide agents read. The app writes it to `.michelangelo/guide.md` in each project.
pub const GUIDE: &str = include_str!("../../../guide/design-guide.md");
/// Where the guide is written in a project, relative to it. The app owns this file and refreshes it.
pub const GUIDE_FILE: &str = ".michelangelo/guide.md";
/// The short `AGENTS.md` written only into a project that has none; an existing one is never touched.
pub const AGENTS_POINTER: &str = "# Michelangelo design project\n\nThe rules for writing `design/page.json` are in `.michelangelo/guide.md`. The Michelangelo MCP server's `get_guide` tool returns the same text. The app keeps that file up to date.\n";
/// The starter design.
pub const TEMPLATE: &str = include_str!("../../../design/page.json");

/// Blank starters offered on the start screen (`sample` is `TEMPLATE`).
pub const BLANK_WEB: &str = include_str!("../../../design/templates/blank-web.json");
pub const BLANK_MOBILE: &str = include_str!("../../../design/templates/blank-mobile.json");

/// The folder named by `MICHELANGELO_DIR`, else `CANVAS_DIR`, when one is set.
pub fn env_workspace() -> Option<PathBuf> {
    ["MICHELANGELO_DIR", "CANVAS_DIR"].iter().find_map(|key| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from))
}

/// The person's Documents folder, where dialogs start.
pub fn documents_dir() -> PathBuf {
    dirs::document_dir().or_else(|| dirs::home_dir().map(|h| h.join("Documents"))).unwrap_or_else(|| PathBuf::from("."))
}

/// The folder the MCP server edits: `env_workspace`, else the design the app opened last,
/// else `~/Documents/Michelangelo`.
pub fn workspace_dir() -> PathBuf {
    env_workspace()
        .or_else(|| recent::Recents::default_list().list().into_iter().map(|r| r.path).find(|p| design_file(p).exists()))
        .unwrap_or_else(|| documents_dir().join("Michelangelo"))
}

/// Contents of a start-screen template: `blank-web`, `blank-mobile`, or `sample`.
pub fn template(id: &str) -> Option<&'static str> {
    match id {
        "blank-web" => Some(BLANK_WEB),
        "blank-mobile" => Some(BLANK_MOBILE),
        "sample" => Some(TEMPLATE),
        _ => None,
    }
}

/// Makes a new design folder from a template. Refuses a folder that already has a design.
pub fn create_workspace(dir: &Path, template_id: &str) -> io::Result<()> {
    let design = template(template_id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("알 수 없는 템플릿: {template_id}")))?;
    if design_file(dir).exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "이미 디자인이 있는 폴더입니다"));
    }
    fs::create_dir_all(dir.join("design"))?;
    fs::write(design_file(dir), design)?;
    seed_app(dir)
}

pub fn design_file(workspace: &Path) -> PathBuf {
    workspace.join("design").join("page.json")
}

/// Gets a project ready to open without changing the person's own files: a missing design file is
/// created from the template, the guide goes to `.michelangelo/guide.md` (rewritten when this app's
/// guide differs), and `AGENTS.md` is written only when the project has none.
pub fn seed_app(workspace: &Path) -> io::Result<()> {
    let file = design_file(workspace);
    if !file.exists() {
        fs::create_dir_all(workspace.join("design"))?;
        fs::write(&file, TEMPLATE)?;
    }
    seed_guide(workspace)
}

/// Writes `.michelangelo/guide.md` when it is missing or out of date, and a short `AGENTS.md` that
/// points to it only when the project has no `AGENTS.md`.
pub fn seed_guide(workspace: &Path) -> io::Result<()> {
    let guide = workspace.join(GUIDE_FILE);
    if fs::read_to_string(&guide).ok().as_deref() != Some(GUIDE) {
        fs::create_dir_all(guide.parent().expect("guide dir"))?;
        atomic_write(&guide, GUIDE)?;
    }
    let agents = workspace.join("AGENTS.md");
    if !agents.exists() {
        fs::write(agents, AGENTS_POINTER)?;
    }
    Ok(())
}

/// What the MCP server needs before its first read: a design file. A new project also gets the guide.
pub fn seed_mcp(workspace: &Path) -> io::Result<()> {
    let file = design_file(workspace);
    if file.exists() {
        return Ok(());
    }
    fs::create_dir_all(file.parent().expect("design dir"))?;
    fs::write(&file, TEMPLATE)?;
    seed_guide(workspace)
}

/// Writes through a temporary file and a rename, so readers never see a half-written file.
pub fn atomic_write(path: &Path, contents: &str) -> io::Result<()> {
    atomic_write_bytes(path, contents.as_bytes())
}

/// `atomic_write` for bytes (thumbnails, recents).
pub fn atomic_write_bytes(path: &Path, contents: &[u8]) -> io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_a_new_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        seed_app(&ws).unwrap();
        assert_eq!(fs::read_to_string(ws.join(GUIDE_FILE)).unwrap(), GUIDE);
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), AGENTS_POINTER);
        assert_eq!(fs::read_to_string(design_file(&ws)).unwrap(), TEMPLATE);
        assert!(!ws.join("AGENTS.md.bak").exists());
        assert!(!ws.join("CLAUDE.md").exists());
    }

    #[test]
    fn never_touches_the_projects_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        fs::create_dir_all(ws.join("design")).unwrap();
        fs::write(design_file(ws), "{\"mine\":true}").unwrap();
        fs::write(ws.join("AGENTS.md"), "my own rules").unwrap();
        fs::create_dir_all(ws.join(".michelangelo")).unwrap();
        fs::write(ws.join(GUIDE_FILE), "old guide").unwrap();
        seed_app(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), "{\"mine\":true}");
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "my own rules");
        assert_eq!(fs::read_to_string(ws.join(GUIDE_FILE)).unwrap(), GUIDE, "an old guide is refreshed");
        assert!(!ws.join("AGENTS.md.bak").exists());
        assert!(!ws.join("CLAUDE.md").exists());
        seed_app(ws).unwrap();
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "my own rules");
    }

    #[test]
    fn mcp_seed_only_fills_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        seed_mcp(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), TEMPLATE);
        assert_eq!(fs::read_to_string(ws.join(GUIDE_FILE)).unwrap(), GUIDE);
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), AGENTS_POINTER);
        fs::write(design_file(ws), "x").unwrap();
        fs::write(ws.join("AGENTS.md"), "mine").unwrap();
        seed_mcp(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), "x");
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "mine");
        assert!(!ws.join("CLAUDE.md").exists());
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("page.json");
        fs::write(&file, "old").unwrap();
        atomic_write(&file, "new").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn workspace_env_precedence() {
        // Env is process-wide, so all cases run in one test.
        let state = tempfile::tempdir().unwrap();
        std::env::set_var(recent::STATE_ENV, state.path());
        std::env::set_var("MICHELANGELO_DIR", "/tmp/a");
        std::env::set_var("CANVAS_DIR", "/tmp/b");
        assert_eq!(workspace_dir(), PathBuf::from("/tmp/a"));
        std::env::remove_var("MICHELANGELO_DIR");
        assert_eq!(workspace_dir(), PathBuf::from("/tmp/b"));
        std::env::remove_var("CANVAS_DIR");
        assert!(workspace_dir().ends_with("Documents/Michelangelo"));
        // Without a folder in the environment, the MCP server follows the design opened last.
        let ws = tempfile::tempdir().unwrap();
        seed_app(ws.path()).unwrap();
        recent::Recents::default_list().touch(ws.path(), None).unwrap();
        assert_eq!(workspace_dir(), ws.path());
        std::env::remove_var(recent::STATE_ENV);
    }

    #[test]
    fn creates_a_workspace_from_a_template() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("new");
        create_workspace(&ws, "blank-mobile").unwrap();
        assert_eq!(fs::read_to_string(design_file(&ws)).unwrap(), BLANK_MOBILE);
        assert_eq!(fs::read_to_string(ws.join(GUIDE_FILE)).unwrap(), GUIDE);
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), AGENTS_POINTER);
        assert!(!ws.join("CLAUDE.md").exists());
        assert!(create_workspace(&ws, "blank-web").is_err());
        assert!(create_workspace(&dir.path().join("x"), "nope").is_err());
    }
}
