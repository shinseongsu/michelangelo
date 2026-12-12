//! Design files in a folder a person names, for "where else is this used": `design/page.json` files
//! inside that folder, a few levels deep. Only that folder is read: symbolic links are never
//! followed (a link to a file or a folder is skipped), and every file found is checked to be inside
//! the folder after resolving its real path.

use std::fs;
use std::path::{Path, PathBuf};

/// How deep below the folder to look for projects (a project is a folder with `design/page.json`).
const MAX_DEPTH: usize = 4;
/// At most this many design files are read.
const MAX_FILES: usize = 50;
/// Larger files are listed with an error instead of being read.
const MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Folders that never hold a design project.
const SKIP: [&str; 6] = ["node_modules", "target", ".git", ".history", "dist", ".michelangelo"];

/// A design file found: its path relative to the folder, and its full path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub relative: String,
    pub path: PathBuf,
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(true)
}

/// Design files under `folder`, leaving out `exclude` (this project's own file). The folder must be
/// an absolute path to a real folder (not a link).
pub fn find_designs(folder: &Path, exclude: Option<&Path>) -> Result<Vec<Found>, String> {
    if !folder.is_absolute() {
        return Err(format!("폴더는 절대 경로여야 합니다: {}", folder.display()));
    }
    if is_link(folder) {
        return Err(format!("심볼릭 링크인 폴더는 읽지 않습니다: {}", folder.display()));
    }
    let root = folder.canonicalize().map_err(|e| format!("폴더를 열 수 없습니다 ({}): {e}", folder.display()))?;
    if !root.is_dir() {
        return Err(format!("폴더가 아닙니다: {}", folder.display()));
    }
    let exclude = exclude.and_then(|p| p.canonicalize().ok());
    let mut out = Vec::new();
    let mut stack = vec![(root.clone(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let design = dir.join("design").join("page.json");
        let design_dir = dir.join("design");
        if !is_link(&design_dir) && !is_link(&design) && fs::symlink_metadata(&design).is_ok_and(|m| m.is_file()) {
            if let Ok(real) = design.canonicalize() {
                if real.starts_with(&root) && exclude.as_ref() != Some(&real) {
                    let relative = real.strip_prefix(&root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    out.push(Found { relative, path: real });
                    if out.len() >= MAX_FILES {
                        break;
                    }
                }
            }
        }
        if depth >= MAX_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut subdirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                !SKIP.contains(&name.as_str()) && !(name.starts_with('.') && name != ".")
            })
            .map(|e| e.path())
            .collect();
        subdirs.sort();
        for d in subdirs.into_iter().rev() {
            stack.push((d, depth + 1));
        }
    }
    out.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(out)
}

/// Reads a found design file, refusing one that grew too large or became a link.
pub fn read_design(found: &Found) -> Result<String, String> {
    if is_link(&found.path) {
        return Err("심볼릭 링크라 읽지 않았습니다".into());
    }
    let size = fs::metadata(&found.path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("파일이 너무 커서 읽지 않았습니다 ({} MB)", size / 1024 / 1024));
    }
    fs::read_to_string(&found.path).map_err(|e| e.to_string())
}

/// Expands a leading `~/` to the home folder.
pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().map(|h| h.join(rest)).unwrap_or_else(|| PathBuf::from(p)),
        None if p == "~" => dirs::home_dir().unwrap_or_else(|| PathBuf::from(p)),
        None => PathBuf::from(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_designs_inside_the_folder_only() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let root = base.join("projects");
        let outside = base.join("outside");
        for p in [root.join("a/design"), root.join("deep/x/b/design"), root.join("node_modules/c/design"), outside.join("secret/design")] {
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("page.json"), "{}").unwrap();
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret"), root.join("linked")).unwrap();
            fs::create_dir_all(root.join("filelink/design")).unwrap();
            std::os::unix::fs::symlink(outside.join("secret/design/page.json"), root.join("filelink/design/page.json")).unwrap();
            std::os::unix::fs::symlink(outside.join("secret/design"), root.join("dirlink-design")).unwrap();
        }
        let found = find_designs(&root, Some(&root.join("a/design/page.json"))).unwrap();
        let names: Vec<&str> = found.iter().map(|f| f.relative.as_str()).collect();
        assert_eq!(names, ["deep/x/b/design/page.json"]);
        assert_eq!(read_design(&found[0]).unwrap(), "{}");
        assert!(find_designs(Path::new("relative/path"), None).is_err());
        #[cfg(unix)]
        assert!(find_designs(&root.join("linked"), None).unwrap_err().contains("심볼릭 링크"));
    }
}
