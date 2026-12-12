//! Workspace layout shared by the Michelangelo app and its MCP server: where the folder is,
//! the bundled templates, seeding, and atomic writes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The design format guide agents read. The app refreshes the workspace copy when it differs.
pub const GUIDE: &str = include_str!("../../../AGENTS.md");
pub const CLAUDE_MD: &str = include_str!("../../../CLAUDE.md");
/// The starter design.
pub const TEMPLATE: &str = include_str!("../../../design/page.json");

/// Files the app seeds into a new workspace, relative to it.
pub const TEMPLATES: [(&str, &str); 3] = [("AGENTS.md", GUIDE), ("CLAUDE.md", CLAUDE_MD), ("design/page.json", TEMPLATE)];

/// `MICHELANGELO_DIR`, else `CANVAS_DIR`, else `~/Documents/Michelangelo`.
pub fn workspace_dir() -> PathBuf {
    for key in ["MICHELANGELO_DIR", "CANVAS_DIR"] {
        if let Some(dir) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            return PathBuf::from(dir);
        }
    }
    let documents = dirs::document_dir().or_else(|| dirs::home_dir().map(|h| h.join("Documents"))).unwrap_or_else(|| PathBuf::from("."));
    documents.join("Michelangelo")
}

pub fn design_file(workspace: &Path) -> PathBuf {
    workspace.join("design").join("page.json")
}

/// Creates the folder agents work in without touching files that already exist, and makes sure
/// agents see the format this version of the app reads (an older guide is kept as `AGENTS.md.bak`).
pub fn seed_app(workspace: &Path) -> io::Result<()> {
    fs::create_dir_all(workspace.join("design"))?;
    for (name, contents) in TEMPLATES {
        let target = workspace.join(name);
        if !target.exists() {
            fs::write(&target, contents)?;
        }
    }
    let guide = workspace.join("AGENTS.md");
    let existing = fs::read_to_string(&guide)?;
    if existing != GUIDE {
        fs::write(workspace.join("AGENTS.md.bak"), existing)?;
        fs::write(&guide, GUIDE)?;
    }
    Ok(())
}

/// What the MCP server needs before its first read: a design file and, if missing, the guide.
pub fn seed_mcp(workspace: &Path) -> io::Result<()> {
    let file = design_file(workspace);
    if file.exists() {
        return Ok(());
    }
    fs::create_dir_all(file.parent().expect("design dir"))?;
    fs::write(&file, TEMPLATE)?;
    let guide = workspace.join("AGENTS.md");
    if !guide.exists() {
        fs::write(guide, GUIDE)?;
    }
    Ok(())
}

/// Writes through a temporary file and a rename, so readers never see a half-written file.
pub fn atomic_write(path: &Path, contents: &str) -> io::Result<()> {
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
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), GUIDE);
        assert_eq!(fs::read_to_string(ws.join("CLAUDE.md")).unwrap(), CLAUDE_MD);
        assert_eq!(fs::read_to_string(design_file(&ws)).unwrap(), TEMPLATE);
        assert!(!ws.join("AGENTS.md.bak").exists());
    }

    #[test]
    fn keeps_existing_design_and_refreshes_old_guide() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        fs::create_dir_all(ws.join("design")).unwrap();
        fs::write(design_file(ws), "{\"mine\":true}").unwrap();
        fs::write(ws.join("AGENTS.md"), "old guide").unwrap();
        fs::write(ws.join("CLAUDE.md"), "custom").unwrap();
        seed_app(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), "{\"mine\":true}");
        assert_eq!(fs::read_to_string(ws.join("CLAUDE.md")).unwrap(), "custom");
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), GUIDE);
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md.bak")).unwrap(), "old guide");
        // A second run with the current guide leaves the backup alone.
        fs::write(ws.join("AGENTS.md.bak"), "kept").unwrap();
        seed_app(ws).unwrap();
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md.bak")).unwrap(), "kept");
    }

    #[test]
    fn mcp_seed_only_fills_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        seed_mcp(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), TEMPLATE);
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), GUIDE);
        fs::write(design_file(ws), "x").unwrap();
        fs::write(ws.join("AGENTS.md"), "mine").unwrap();
        seed_mcp(ws).unwrap();
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), "x");
        assert_eq!(fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "mine");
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
        std::env::set_var("MICHELANGELO_DIR", "/tmp/a");
        std::env::set_var("CANVAS_DIR", "/tmp/b");
        assert_eq!(workspace_dir(), PathBuf::from("/tmp/a"));
        std::env::remove_var("MICHELANGELO_DIR");
        assert_eq!(workspace_dir(), PathBuf::from("/tmp/b"));
        std::env::remove_var("CANVAS_DIR");
        assert!(workspace_dir().ends_with("Documents/Michelangelo"));
    }
}
