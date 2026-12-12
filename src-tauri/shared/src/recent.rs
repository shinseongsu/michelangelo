//! The start screen's 최근 항목: which design folders were opened, under what name, and their cover pictures.
//! Kept in the app's data folder (`recent.json`, `thumbnails/`), shared by the app and the MCP server.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Overrides the data folder (tests, or running a second copy of the app beside the installed one).
pub const STATE_ENV: &str = "MICHELANGELO_STATE_DIR";
const MAX: usize = 30;

/// `MICHELANGELO_STATE_DIR`, else `~/Library/Application Support/com.local.michelangelo` (per-OS data folder).
pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(STATE_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("com.local.michelangelo")
}

/// Where a folder's cover picture is stored: `thumbnails/<FNV-1a of the path>.jpg`.
pub fn thumbnail_file(workspace: &Path) -> PathBuf {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in workspace.to_string_lossy().as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    state_dir().join("thumbnails").join(format!("{hash:016x}.jpg"))
}

/// The folder's own name, used until the person renames the entry.
pub fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Standard base64 with padding, for `data:` URLs.
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub path: PathBuf,
    pub name: String,
    /// Milliseconds since the Unix epoch.
    pub opened_at: u64,
}

/// The list in `recent.json`, newest first.
pub struct Recents {
    file: PathBuf,
}

impl Recents {
    pub fn default_list() -> Self {
        Self::at(state_dir().join("recent.json"))
    }

    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    /// The entries; a missing or unreadable file is an empty list.
    pub fn list(&self) -> Vec<Recent> {
        fs::read_to_string(&self.file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn write(&self, list: &[Recent]) -> io::Result<()> {
        fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")))?;
        let text = serde_json::to_string_pretty(list).map_err(io::Error::other)?;
        crate::atomic_write(&self.file, &text)
    }

    /// Puts `path` at the top, keeping its name unless `name` gives a new one.
    pub fn touch(&self, path: &Path, name: Option<&str>) -> io::Result<()> {
        let mut list = self.list();
        let old = list.iter().position(|r| r.path == path).map(|i| list.remove(i));
        let name = name.map(str::to_string).or(old.map(|r| r.name)).unwrap_or_else(|| folder_name(path));
        let opened_at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or_default();
        list.insert(0, Recent { path: path.to_path_buf(), name, opened_at });
        list.truncate(MAX);
        self.write(&list)
    }

    pub fn rename(&self, path: &Path, name: &str) -> io::Result<()> {
        let mut list = self.list();
        let entry = list.iter_mut().find(|r| r.path == path).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "최근 항목에 없습니다"))?;
        entry.name = name.trim().to_string();
        self.write(&list)
    }

    /// Takes `path` off the list (the folder itself is left alone).
    pub fn remove(&self, path: &Path) -> io::Result<()> {
        let mut list = self.list();
        list.retain(|r| r.path != path);
        self.write(&list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_rename_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let recents = Recents::at(dir.path().join("recent.json"));
        assert!(recents.list().is_empty());
        recents.touch(Path::new("/a/One"), None).unwrap();
        recents.touch(Path::new("/b/Two"), Some("둘")).unwrap();
        recents.touch(Path::new("/a/One"), None).unwrap();
        let names: Vec<_> = recents.list().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["One", "둘"]);
        recents.rename(Path::new("/a/One"), " 하나 ").unwrap();
        recents.remove(Path::new("/b/Two")).unwrap();
        let list = recents.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "하나");
        let text = fs::read_to_string(dir.path().join("recent.json")).unwrap();
        assert!(text.contains("\"openedAt\""));
    }

    #[test]
    fn base64_matches_the_standard_alphabet() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn thumbnail_names_hash_the_path() {
        let name = thumbnail_file(Path::new("/x/y"));
        assert_eq!(name.extension().unwrap(), "jpg");
        assert_eq!(name.file_stem().unwrap().len(), 16);
        assert_ne!(thumbnail_file(Path::new("/x/z")), name);
    }
}

/// Decodes standard base64 (with or without padding); `None` on a bad letter.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = T.iter().position(|x| *x == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod base64_tests {
    #[test]
    fn decodes_what_it_encodes() {
        for s in [&b""[..], b"a", b"ab", b"abc", b"\x00\xff\x10hello"] {
            assert_eq!(super::base64_decode(&super::base64(s)).unwrap(), s);
        }
    }
}
