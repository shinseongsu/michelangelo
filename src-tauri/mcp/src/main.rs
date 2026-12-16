//! MCP server (stdio) for Claude, Codex, and other agents. It edits the same design/page.json the
//! Michelangelo app watches, so every change shows up in the open app (and can be undone there).

use std::fs;
use std::path::{Path, PathBuf};

use std::time::Duration;

use michelangelo_core::library::external::Design;
use michelangelo_core::tools::{self, Outcome, ToolContext};
use michelangelo_shared::branches::FileBranches;
use michelangelo_shared::history::FileHistory;
use michelangelo_shared::recent::{base64, base64_decode};
use michelangelo_shared::{atomic_write, design_file, designs, seed_mcp, site_check, workspace_dir, GUIDE};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, ServiceExt};
use serde_json::Value;

/// Deeply nested designs recurse deeply; tool calls run on a thread with room for that.
const STACK: usize = 256 * 1024 * 1024;

const GUIDE_URI: &str = "michelangelo://guide";

pub struct Michelangelo {
    workspace: PathBuf,
    file: PathBuf,
    tools: Vec<Tool>,
}

impl Michelangelo {
    pub fn new(workspace: PathBuf) -> anyhow::Result<Self> {
        let tools = tools::tools().into_iter().map(serde_json::from_value).collect::<Result<Vec<Tool>, _>>()?;
        Ok(Self { file: design_file(&workspace), workspace, tools })
    }

    /// Reads the design, runs the tool in the Rust core, and writes what it returns.
    pub fn call(&self, name: &str, args: &Value) -> Outcome {
        let fail = |text: String| Outcome { text, is_error: true, ..Default::default() };
        if let Err(e) = seed_mcp(&self.workspace) {
            return fail(format!("작업 폴더를 만들 수 없습니다: {e}"));
        }
        let text = match fs::read_to_string(&self.file) {
            Ok(t) => t,
            Err(e) => return fail(format!("파일을 읽을 수 없습니다: {e}")),
        };
        let export_file = (name == "export_html").then(|| {
            let out = args.get("path").and_then(Value::as_str).unwrap_or("site.html");
            resolve(&self.workspace, out).to_string_lossy().into_owned()
        });
        let design_file = self.file.to_string_lossy();
        let rules = fs::read_to_string(self.workspace.join(michelangelo_core::check::RULES_FILE)).ok();
        let guidelines = fs::read_to_string(self.workspace.join(michelangelo_core::check::GUIDELINES_FILE)).ok();
        let history = FileHistory::new(&self.workspace);
        let host = Host { workspace: &self.workspace, file: &self.file, branches: FileBranches::new(&self.workspace) };
        let ctx = ToolContext {
            design_file: &design_file,
            guide: GUIDE,
            export_file: export_file.as_deref(),
            rules: rules.as_deref(),
            guidelines: guidelines.as_deref(),
            history: Some(&history),
            host: Some(&host),
        };
        let run = || tools::run_tool(name, args, &text, &ctx);
        let outcome = match std::thread::scope(|s| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, run).map(|h| h.join())) {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => return fail("내부 오류: 도구 실행이 멈췄습니다".into()),
            Err(e) => return fail(format!("내부 오류: {e}")),
        };
        if let Some(next) = &outcome.write {
            // The design before an agent's first edit in a while stays as a version, so a person can compare and go back.
            if let Err(e) = history.checkpoint(&text, "AI 편집 전") {
                eprintln!("[michelangelo-mcp] could not keep a version: {e}");
            }
            if let Err(e) = atomic_write(&self.file, next) {
                return fail(format!("저장하지 못했습니다: {e}"));
            }
        }
        for (path, text) in outcome.file.iter().chain(outcome.files.iter()) {
            let target = resolve(&self.workspace, path);
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(e) = atomic_write(&target, text) {
                return fail(format!("파일을 쓰지 못했습니다: {e}"));
            }
        }
        if let (Some(html), Some(path)) = (&outcome.export_html, &export_file) {
            if let Err(e) = fs::write(path, html) {
                return fail(format!("내보내지 못했습니다: {e}"));
            }
        }
        outcome
    }
}

/// What the tools need of this machine: other design folders, and the open app for `check_site`.
struct Host<'a> {
    workspace: &'a Path,
    file: &'a Path,
    branches: FileBranches,
}

impl tools::Host for Host<'_> {
    fn designs_in(&self, folder: &str) -> Result<Vec<Design>, String> {
        let found = designs::find_designs(&designs::expand_home(folder.trim()), Some(self.file))?;
        Ok(found.iter().map(|f| Design { file: f.relative.clone(), text: designs::read_design(f) }).collect())
    }

    fn check_site(&self, args: &Value) -> Result<Value, String> {
        let timeout = args.get("timeoutSeconds").and_then(Value::as_u64).unwrap_or(600);
        site_check::ask(self.workspace, args, Duration::from_secs(4), Duration::from_secs(timeout))
    }

    fn render_frames(&self, args: &Value) -> Result<(Vec<u8>, Vec<u8>), String> {
        let mut request = args.clone();
        request["kind"] = Value::from("render");
        let answer = site_check::ask(self.workspace, &request, Duration::from_secs(4), Duration::from_secs(120)).map_err(|e| {
            e.replace("점검하지 못했습니다", "그리지 못했습니다")
                .replace("check_site는 앱 창 안의 브라우저로 axe-core를 돌리므로", "diff_image는 앱 창 안에서 프레임을 그리므로")
                .replace(" 앱 없이 쓸 수 있는 것은 check_accessibility입니다.", " 앱 없이 쓸 수 있는 것은 compare_versions입니다.")
        })?;
        let png = |k: &str| -> Result<Vec<u8>, String> {
            let text = answer.get(k).and_then(Value::as_str).ok_or_else(|| format!("앱이 {k} 그림을 주지 않았습니다"))?;
            base64_decode(text).ok_or_else(|| format!("앱이 준 {k} 그림을 읽을 수 없습니다"))
        };
        Ok((png("before")?, png("after")?))
    }

    fn read_text(&self, path: &str) -> Result<String, String> {
        fs::read_to_string(resolve(self.workspace, path)).map_err(|e| format!("{path}: {e}"))
    }

    fn list_files(&self, dir: &str) -> Result<Vec<String>, String> {
        let root = resolve(self.workspace, dir);
        if !root.is_dir() {
            return Err(format!("{dir}: 폴더가 없습니다"));
        }
        let mut out = Vec::new();
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((at, depth)) = stack.pop() {
            let Ok(entries) = fs::read_dir(&at) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || ["node_modules", "dist", "build", "target"].contains(&name.as_str()) {
                    continue;
                }
                if path.is_dir() {
                    if depth < 12 {
                        stack.push((path, depth + 1));
                    }
                } else if [".tsx", ".ts", ".jsx", ".js", ".vue", ".svelte"].iter().any(|x| name.ends_with(x)) && !name.ends_with(".d.ts") {
                    out.push(path.to_string_lossy().into_owned());
                    if out.len() >= 20_000 {
                        return Ok(out);
                    }
                }
            }
        }
        out.sort();
        Ok(out)
    }

    fn branches(&self) -> Option<&dyn michelangelo_core::review::branch::Branches> {
        Some(&self.branches)
    }
}

/// Like Node's `path.resolve(base, p)`: absolute paths win, `.` and `..` are folded.
fn resolve(base: &Path, p: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(p).components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

impl ServerHandler for Michelangelo {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_resources().build())
            .with_server_info(Implementation::new("michelangelo", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _context: RequestContext<RoleServer>) -> Result<CallToolResponse, McpError> {
        let args = request.arguments.map(Value::Object).unwrap_or(Value::Null);
        let outcome = self.call(&request.name, &args);
        let mut content = vec![ContentBlock::text(outcome.text)];
        if let Some(png) = &outcome.image {
            content.push(ContentBlock::image(base64(png), "image/png"));
        }
        Ok(if outcome.is_error { CallToolResult::error(content) } else { CallToolResult::success(content) }.into())
    }

    async fn list_resources(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(vec![Resource::new(GUIDE_URI, "guide").with_title("Design format guide").with_mime_type("text/markdown")]))
    }

    async fn read_resource(&self, request: ReadResourceRequestParams, _context: RequestContext<RoleServer>) -> Result<ReadResourceResponse, McpError> {
        if request.uri != GUIDE_URI {
            return Err(McpError::resource_not_found(format!("unknown resource {}", request.uri), None));
        }
        let guidelines = fs::read_to_string(self.workspace.join(michelangelo_core::check::GUIDELINES_FILE)).ok();
        let text = tools::guide_with_guidelines(GUIDE, guidelines.as_deref());
        Ok(ReadResourceResult::new(vec![ResourceContents::text(text, GUIDE_URI).with_mime_type("text/markdown")]).into())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let server = Michelangelo::new(workspace_dir())?;
    let service = server.serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(ws: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(design_file(ws)).unwrap()).unwrap()
    }

    #[test]
    fn tool_calls_seed_edit_and_export() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let server = Michelangelo::new(ws.clone()).unwrap();
        let names: Vec<&str> = server.tools.iter().map(|t| t.name.as_ref()).collect();
        assert_eq!(
            names,
            [
                "get_guide",
                "get_outline",
                "get_layers",
                "add_layers",
                "update_layer",
                "set_override",
                "move_layer",
                "delete_layers",
                "replace_document",
                "validate",
                "check_design",
                "check_accessibility",
                "check_writing",
                "fix_issues",
                "export_html",
                "check_site",
                "find_external_usages",
                "get_notes",
                "add_note",
                "resolve_note",
                "reply_note",
                "find_usages",
                "find_unused",
                "rename_token",
                "make_token_palette",
                "get_component_spec",
                "make_spec_sheet",
                "report_design_system",
                "get_tokens",
                "set_token",
                "set_collection",
                "select_modes",
                "list_versions",
                "save_version",
                "compare_versions",
                "restore_version",
                "mark_ready",
                "diff_image",
                "list_branches",
                "create_branch",
                "switch_branch",
                "merge_branch",
                "update_branch",
                "request_review",
                "decide_review",
                "get_reviews",
                "export_tokens",
                "import_tokens",
                "get_code",
                "check_code_props",
                "import_code_component"
            ]
        );
        assert_eq!(server.call("get_guide", &json!({})).text, GUIDE);

        let outline = server.call("get_outline", &json!({ "maxDepth": 1 }));
        assert!(!outline.is_error && outline.text.contains("home"), "{}", outline.text);
        assert!(ws.join(".michelangelo/guide.md").exists());

        let added =
            server.call("add_layers", &json!({ "parentId": "hero", "layers": [{ "type": "text", "x": 0, "y": 0, "width": 10, "height": 10, "text": "Hi" }] }));
        assert!(!added.is_error, "{}", added.text);
        let id = added.text.trim_start_matches("추가함: ").to_string();
        assert!(fs::read_to_string(design_file(&ws)).unwrap().contains(&id));

        let before = read(&ws);
        let rejected = server.call("update_layer", &json!({ "id": id, "changes": { "width": "wide" } }));
        assert!(rejected.is_error);
        assert_eq!(read(&ws), before, "a rejected edit leaves the file alone");

        let exported = server.call("export_html", &json!({ "path": "out/../page.html" }));
        assert!(!exported.is_error, "{}", exported.text);
        assert_eq!(exported.text, format!("내보냄: {}", ws.join("page.html").display()));
        assert!(fs::read_to_string(ws.join("page.html")).unwrap().contains("<html"));
    }

    #[test]
    fn edits_keep_a_version_before_them_and_versions_compare() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let server = Michelangelo::new(ws.clone()).unwrap();
        let before = fs::read_to_string({
            server.call("get_outline", &json!({}));
            design_file(&ws)
        })
        .unwrap();
        let edit = server.call("update_layer", &json!({ "id": "hero", "changes": { "name": "Hero v2" } }));
        assert!(!edit.is_error, "{}", edit.text);
        let list: Value = serde_json::from_str(&server.call("list_versions", &json!({})).text).unwrap();
        let first = &list["versions"][0];
        assert_eq!(first["label"], "AI 편집 전");
        assert!(ws.join("design/.history/index.json").exists());
        let id = first["id"].as_str().unwrap();
        let diff = server.call("compare_versions", &json!({ "from": id, "format": "text" }));
        assert!(diff.text.contains("name: \"Hero\" → \"Hero v2\"") || diff.text.contains("Hero v2"), "{}", diff.text);
        // A second edit right after does not keep another automatic version.
        server.call("update_layer", &json!({ "id": "hero", "changes": { "name": "Hero v3" } }));
        let list: Value = serde_json::from_str(&server.call("list_versions", &json!({})).text).unwrap();
        assert_eq!(list["versions"].as_array().unwrap().len(), 1);
        let back = server.call("restore_version", &json!({ "id": id }));
        assert!(!back.is_error, "{}", back.text);
        assert_eq!(fs::read_to_string(design_file(&ws)).unwrap(), before);
    }

    #[test]
    fn branches_reviews_and_token_files() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let server = Michelangelo::new(ws.clone()).unwrap();
        server.call("get_outline", &json!({}));
        let made = server.call("create_branch", &json!({ "name": "시안 B", "by": "디자이너" }));
        assert!(!made.is_error, "{}", made.text);
        let state: Value = serde_json::from_str(&server.call("list_branches", &json!({})).text).unwrap();
        let id = state["current"].as_str().unwrap().to_string();
        assert_ne!(id, "main");
        assert!(!server.call("update_layer", &json!({ "id": "hero", "changes": { "name": "Hero B" } })).is_error);
        let asked = server.call("request_review", &json!({ "branch": id, "reviewers": ["리드"], "by": "디자이너" }));
        assert!(!asked.is_error, "{}", asked.text);
        assert!(!server.call("switch_branch", &json!({ "id": "main" })).is_error);
        assert!(!fs::read_to_string(design_file(&ws)).unwrap().contains("Hero B"), "main is untouched");
        let merged = server.call("merge_branch", &json!({ "id": id, "by": "리드" }));
        assert!(!merged.is_error && merged.text.starts_with("주의: 이 브랜치의 검토 요청"), "{}", merged.text);
        assert!(fs::read_to_string(design_file(&ws)).unwrap().contains("Hero B"));
        let reviews: Value = serde_json::from_str(&server.call("get_reviews", &json!({})).text).unwrap();
        assert_eq!(reviews["reviews"][0]["branch"], json!(id), "the review came with the branch");

        assert!(!server.call("set_token", &json!({ "id": "space", "kind": "number", "value": 8 })).is_error);
        let out = server.call("export_tokens", &json!({ "path": "design/tokens.tokens.json" }));
        assert!(!out.is_error, "{}", out.text);
        let file: Value = serde_json::from_str(&fs::read_to_string(ws.join("design/tokens.tokens.json")).unwrap()).unwrap();
        assert_eq!(file["color"]["space"]["$value"], json!({ "value": 8, "unit": "px" }));
        let before = read(&ws);
        let back = server.call("import_tokens", &json!({ "path": "design/tokens.tokens.json", "replace": true }));
        assert!(!back.is_error && back.text.contains("같음 1개"), "{}", back.text);
        assert_eq!(read(&ws)["tokens"], before["tokens"]);
        // No app is open: diff_image says so instead of waiting.
        let pic = server.call("diff_image", &json!({ "frame": "home", "from": "current" }));
        assert!(pic.is_error && pic.text.contains("열고 있지 않아"), "{}", pic.text);
    }

    #[test]
    fn deeply_nested_designs_work() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        // Written as text: building and dropping such a value would itself need a deep stack.
        let depth = 1000;
        let open = (0..depth).map(|i| format!(r#"{{"id":"f{i}","type":"frame","x":0,"y":0,"width":1,"height":1,"children":["#)).collect::<String>();
        let leaf = r#"{"id":"leaf","type":"rectangle","x":0,"y":0,"width":1,"height":1}"#;
        let text = format!(r#"{{"version":2,"nodes":[{open}{leaf}{}]}}"#, "]}".repeat(depth));
        fs::create_dir_all(ws.join("design")).unwrap();
        fs::write(design_file(ws), text).unwrap();
        let server = Michelangelo::new(ws.to_path_buf()).unwrap();
        assert_eq!(server.call("validate", &json!({})).text, "문제 없음");
        assert!(!server.call("export_html", &json!({})).is_error);
    }

    #[test]
    fn checks_read_the_projects_rules_and_guidelines() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        fs::create_dir_all(ws.join("design")).unwrap();
        let doc = json!({ "version": 2, "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 390, "height": 800, "children": [
            { "id": "home-title", "type": "text", "name": "Title", "x": 0, "y": 0, "width": 300, "height": 30, "text": "결제를 클릭하세요.", "style": { "fontSize": 24 } }
        ] }] });
        fs::write(design_file(ws), doc.to_string()).unwrap();
        let server = Michelangelo::new(ws.to_path_buf()).unwrap();
        assert_eq!(server.call("get_guide", &json!({})).text, GUIDE, "no guidelines file, only the guide");

        fs::write(
            ws.join("design/guidelines.md"),
            "# Voice

Short, friendly sentences.",
        )
        .unwrap();
        fs::write(ws.join("design/check-rules.json"), r#"{ "writing": { "dictionary": [{ "find": "클릭하세요", "replace": "눌러 주세요" }] } }"#).unwrap();
        let guide = server.call("get_guide", &json!({})).text;
        assert!(guide.starts_with(GUIDE.trim_end()) && guide.ends_with("Short, friendly sentences.\n"), "{guide}");

        let report: Value = serde_json::from_str(&server.call("check_writing", &json!({})).text).unwrap();
        assert_eq!(report["summary"]["byRule"], json!({ "dictionary": 1, "no-title-period": 1 }));
        let preview = server.call("fix_issues", &json!({ "dryRun": true }));
        assert!(preview.text.starts_with("미리보기 2개"), "{}", preview.text);
        assert_eq!(read(ws)["nodes"][0]["children"][0]["text"], json!("결제를 클릭하세요."), "a preview saves nothing");
        let fixed = server.call("fix_issues", &json!({ "kind": "writing" }));
        assert!(!fixed.is_error, "{}", fixed.text);
        assert_eq!(read(ws)["nodes"][0]["children"][0]["text"], json!("결제를 눌러 주세요"));
        assert_eq!(server.call("fix_issues", &json!({})).text, "고칠 것이 없습니다");
    }

    #[test]
    fn other_folders_and_the_site_check_need_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("design")).unwrap();
        let doc = json!({ "version": 2, "tokens": [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#3355ff" }], "nodes": [
            { "id": "home", "type": "frame", "x": 0, "y": 0, "width": 10, "height": 10, "style": { "background": "var(--token-brand)" } }] });
        fs::write(design_file(&ws), doc.to_string()).unwrap();
        let server = Michelangelo::new(ws.clone()).unwrap();
        let others = root.join("others");
        fs::create_dir_all(others.join("shop/design")).unwrap();
        fs::copy(design_file(&ws), others.join("shop/design/page.json")).unwrap();
        fs::create_dir_all(root.join("secret/design")).unwrap();
        fs::copy(design_file(&ws), root.join("secret/design/page.json")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("secret"), others.join("link")).unwrap();
        let token = "brand";
        let found = server.call("find_external_usages", &json!({ "folder": others.to_string_lossy(), "token": token }));
        assert!(!found.is_error, "{}", found.text);
        let found: Value = serde_json::from_str(&found.text).unwrap();
        assert_eq!(found["searched"], json!(1), "the linked folder is not followed: {found}");
        assert_eq!(found["files"][0]["file"], json!("shop/design/page.json"));
        assert_eq!(found["files"][0]["sameValue"], json!(true));
        assert!(server.call("find_external_usages", &json!({ "folder": "relative", "token": token })).is_error);

        // No app has this project open: the check stops after a few seconds and says why.
        let started = std::time::Instant::now();
        let site = server.call("check_site", &json!({}));
        assert!(site.is_error && site.text.contains("열고 있지 않아"), "{}", site.text);
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(fs::read_dir(ws.join(site_check::DIR)).unwrap().count(), 0);
    }

    #[test]
    fn broken_file_is_reported_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        fs::create_dir_all(ws.join("design")).unwrap();
        fs::write(design_file(ws), "{ nope").unwrap();
        let server = Michelangelo::new(ws.to_path_buf()).unwrap();
        let r = server.call("delete_layers", &json!({ "ids": ["home"] }));
        assert!(r.is_error && r.text.starts_with("현재 파일이 올바르지 않아"), "{}", r.text);
        assert_eq!(fs::read_to_string(design_file(ws)).unwrap(), "{ nope");
    }
}
