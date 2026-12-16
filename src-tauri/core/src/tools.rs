//! The MCP tools as pure functions: no file system, no protocol. The MCP server reads
//! design/page.json, calls `run_tool`, and writes `write` (and `export_html`) back atomically.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Map, Value};

use crate::check::{self, Kind};
use crate::doc::{canvas_pages, find_by_id, find_by_id_mut, find_node, insert_nodes, move_node, nodes_on_page, remove_nodes};
use crate::js;
use crate::validate::{doc_warnings, parse_doc};

pub struct ToolContext<'a> {
    /// Absolute path of design/page.json, shown by get_outline.
    pub design_file: &'a str,
    /// The design format guide.
    pub guide: &'a str,
    /// Absolute path export_html writes to, resolved by the host from `path` against the workspace.
    pub export_file: Option<&'a str>,
    /// The project's `design/check-rules.json`, when it has one.
    pub rules: Option<&'a str>,
    /// The project's `design/guidelines.md`, when it has one; get_guide returns it after the guide.
    pub guidelines: Option<&'a str>,
    /// The project's versions (`design/.history`), for the version tools.
    pub history: Option<&'a (dyn crate::review::History + Sync)>,
    /// What only the host can do: read other design folders, and ask the open app to check the site.
    pub host: Option<&'a (dyn Host + Sync)>,
}

/// What the MCP server does outside this crate.
pub trait Host {
    /// The design files (`design/page.json`) inside a folder a person named, never outside it.
    fn designs_in(&self, folder: &str) -> Result<Vec<crate::library::external::Design>, String>;
    /// Runs axe-core on the exported site in the open app and returns its report.
    fn check_site(&self, args: &Value) -> Result<Value, String>;
    /// Asks the open app to draw one frame of two versions (`frame`, `from`, `to`) as PNGs.
    fn render_frames(&self, _args: &Value) -> Result<(Vec<u8>, Vec<u8>), String> {
        Err("이 환경에서는 프레임을 그릴 수 없습니다".into())
    }
    /// Reads a text file the agent named (relative to the project, or absolute).
    fn read_text(&self, _path: &str) -> Result<String, String> {
        Err("이 환경에서는 파일을 읽을 수 없습니다".into())
    }
    /// Source files (`.tsx`, `.ts`, `.jsx`, `.js`, `.vue`, `.svelte`) under a folder the agent named,
    /// as paths `read_text` takes; `node_modules` and hidden folders are left out.
    fn list_files(&self, _dir: &str) -> Result<Vec<String>, String> {
        Err("이 환경에서는 폴더를 읽을 수 없습니다".into())
    }
    /// The project's design branches (`design/.branches`).
    fn branches(&self) -> Option<&dyn crate::review::branch::Branches> {
        None
    }
}

/// The format guide followed by the project's own guidelines, when it has them.
pub fn guide_with_guidelines(guide: &str, guidelines: Option<&str>) -> String {
    match guidelines.map(str::trim).filter(|g| !g.is_empty()) {
        None => guide.to_string(),
        Some(g) => format!("{}\n\n---\n\n# Project guidelines ({})\n\nThese are this project's own rules, written by its team. Follow them when you design or write copy.\n\n{g}\n", guide.trim_end(), check::GUIDELINES_FILE),
    }
}

/// What one tool call produced.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub text: String,
    pub is_error: bool,
    /// New, already validated contents of design/page.json.
    pub write: Option<String>,
    /// HTML for the export file.
    pub export_html: Option<String>,
    /// A PNG picture to return with the text (`diff_image`).
    pub image: Option<Vec<u8>>,
    /// A file to write: path as the agent gave it (relative to the project) and its text (`export_tokens`).
    pub file: Option<(String, String)>,
    /// More files to write the same way (`get_code` with `dir`).
    pub files: Vec<(String, String)>,
}

pub(crate) fn ok(text: impl Into<String>) -> Outcome {
    Outcome { text: text.into(), ..Default::default() }
}

pub(crate) fn fail(text: impl Into<String>) -> Outcome {
    Outcome { text: text.into(), is_error: true, ..Default::default() }
}

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// The tool definitions (name, title, description, inputSchema, annotations).
pub fn tools() -> Vec<Value> {
    let any = json!({ "type": "object", "additionalProperties": {} });
    let str_ = json!({ "type": "string" });
    let tool = |name: &str, title: &str, description: &str, schema: Value, annotations: Option<Value>| {
        let mut t = Map::new();
        t.insert("name".into(), json!(name));
        t.insert("title".into(), json!(title));
        t.insert("description".into(), json!(description));
        t.insert("inputSchema".into(), schema);
        if let Some(a) = annotations {
            t.insert("annotations".into(), a);
        }
        Value::Object(t)
    };
    let read_only = || Some(json!({ "readOnlyHint": true }));
    let destructive = || Some(json!({ "destructiveHint": true }));
    let mut list = vec![
        tool(
            "get_guide",
            "디자인 파일 형식 안내",
            "Returns the Michelangelo design format guide (layers, stacks, components, variants, breakpoints, interactions), followed by the project's own guidelines (design/guidelines.md) when it has them. Read it before editing. section returns one section by its heading (or the start of it, such as \"Checks\" or \"Review notes\"), from the guide or the guidelines; section \"list\" lists the headings.",
            obj(json!({ "section": { "type": "string", "description": "A heading, or \"list\" for the list of headings; default the whole guide" } }), &[]),
            read_only(),
        ),
        tool(
            "get_outline",
            "레이어 구조 보기",
            "Lists layers as an indented tree, grouped by canvas page when the document has pages: id, type, name, text, position and size, and tags for components, instances, stacks, and breakpoints. Use it to find ids.",
            obj(json!({ "maxDepth": { "type": "integer", "minimum": 1, "description": "How many levels to show; default all" } }), &[]),
            read_only(),
        ),
        tool(
            "get_layers",
            "레이어 JSON 보기",
            "Returns the full JSON of the given layers (including children) or of any object with that id, such as a breakpoint or variant. Omit ids for the whole document.",
            obj(json!({ "ids": { "type": "array", "items": str_ } }), &[]),
            read_only(),
        ),
        tool(
            "add_layers",
            "레이어 추가",
            "Adds layers (with any children) to a frame, or to the canvas when parentId is null. Layers follow the guide format; missing ids are generated. Returns the new ids.",
            obj(
                json!({
                    "parentId": { "type": ["string", "null"], "description": "Frame to add into, or null for a new top-level frame/page" },
                    "index": { "type": "integer", "minimum": 0, "description": "Position among the parent's children; default last (on top)" },
                    "layers": { "type": "array", "items": any },
                }),
                &["parentId", "layers"],
            ),
            None,
        ),
        tool(
            "update_layer",
            "레이어 수정",
            "Changes fields of a layer, or of any object with that id such as a breakpoint or variant. `style` is merged key by key; a null value removes a field or style key.",
            obj(json!({ "id": str_, "changes": any }), &["id", "changes"]),
            None,
        ),
        tool(
            "set_override",
            "오버라이드 설정",
            "Sets how one layer looks in a component instance, a breakpoint, or a variant, without changing the shared design. target is the instance, breakpoint, or variant id; layerId is the layer inside it (for a layer inside an instance at a breakpoint, use \"<instance id>::<layer id>\"). Null values remove that override field; pass reset: true to drop the layer's override entirely.",
            obj(json!({ "target": str_, "layerId": str_, "override": any, "reset": { "type": "boolean" } }), &["target", "layerId"]),
            None,
        ),
        tool(
            "move_layer",
            "레이어 이동",
            "Moves a layer into another frame (or to the canvas with null) at the given index.",
            obj(json!({ "id": str_, "parentId": { "type": ["string", "null"] }, "index": { "type": "integer", "minimum": 0 } }), &["id", "parentId"]),
            None,
        ),
        tool(
            "delete_layers",
            "레이어 삭제",
            "Deletes layers and their children. The open app can undo it with Cmd+Z.",
            obj(json!({ "ids": { "type": "array", "items": str_, "minItems": 1 } }), &["ids"]),
            destructive(),
        ),
        tool(
            "replace_document",
            "문서 전체 교체",
            "Replaces the whole design with a new document ({ \"version\": 2, \"nodes\": [...] }). Prefer the smaller tools for edits.",
            obj(json!({ "document": any }), &["document"]),
            destructive(),
        ),
        tool("validate", "검사", "Checks the design file and lists any problems.", obj(json!({}), &[]), read_only()),
        tool(
            "check_design",
            "디자인 점검",
            "Finds colors, corner radii, spacing, and font sizes written by hand where a design value (token) has the same or a close value, and screen pattern rules from design/check-rules.json. Returns JSON: summary, token coverage for the document and each canvas page, frequent values that could become tokens (candidates), and findings with nodeId, JSON path, current value, suggested token, and whether fix_issues may apply the fix on its own (fixable).",
            check_schema(),
            read_only(),
        ),
        tool(
            "check_accessibility",
            "접근성 점검",
            "Checks WCAG 2.x text contrast in the light and dark theme, the size of pressable layers (24px minimum, 44px recommended), images without alt, and button components without pressed or disabled variants. Returns JSON like check_design. Text breaking at larger font sizes is measured by the editor's 문구 점검, not here.",
            check_schema(),
            read_only(),
        ),
        tool(
            "check_writing",
            "문체 점검",
            "Checks copy against the project's writing rules in design/check-rules.json: a dictionary of words to replace, sentence endings (해요체 or 합니다체), no period after a title or button label, and no double spaces between words. Returns JSON like check_design, with the rewritten copy as the suggestion.",
            check_schema(),
            read_only(),
        ),
        tool(
            "fix_issues",
            "점검 결과 고치기",
            "Applies fixes from check_design, check_accessibility, and check_writing. Without keys it applies every fix marked fixable (same-value tokens and rule-file rewrites, which keep the look). With keys it applies exactly those findings, including suggestions that change the look. dryRun lists the changes without saving. The open app can undo it with Cmd+Z.",
            obj(
                json!({
                    "kind": { "type": "string", "description": "design, accessibility, or writing; default all three" },
                    "keys": { "type": "array", "items": str_, "description": "Finding keys from a check; default every fixable finding" },
                    "dryRun": { "type": "boolean", "description": "List the changes without saving" },
                }),
                &[],
            ),
            None,
        ),
        tool(
            "export_html",
            "HTML 내보내기",
            "Exports the site (each top-level frame is a page; breakpoints become media queries) to one HTML file and returns its path.",
            obj(json!({ "path": { "type": "string", "description": "Output file; default <workspace>/site.html" }, "startPage": str_ }), &[]),
            None,
        ),
        tool(
            "check_site",
            "내보낸 사이트 접근성 점검",
            "Runs axe-core (the open-source accessibility engine) on the exported site, page by page, and maps each problem back to its layer: rule, impact, help text and link, and for each element nodeId, page, and the HTML. axe-core needs a real browser, so this asks the Michelangelo app to run it in its window: the app must be open on this same project folder, or the call fails after a few seconds and nothing is checked. It complements check_accessibility, which reads the design file and works without the app.",
            obj(
                json!({
                    "page": { "type": "string", "description": "Site page (top-level frame) id; default every page" },
                    "timeoutSeconds": { "type": "integer", "minimum": 5, "description": "How long to wait for the app; default 600 (a site of 450 pages takes about 90 seconds)" },
                }),
                &[],
            ),
            read_only(),
        ),
        tool(
            "find_external_usages",
            "다른 디자인 파일에서 찾기",
            "Finds where other design files on this computer use this design's token (token id) or main component (component id; matched by id, else by name): give folder, an absolute path the person named. Only design/page.json files inside that folder (a few levels deep) are read, never through symbolic links or outside it. Each file says whether it defines the token or component, whether its value (or the component's layer structure) is the same as here, and its uses with nodeId, page, and path.",
            obj(
                json!({
                    "folder": { "type": "string", "description": "Absolute path of a folder to search" },
                    "token": str_,
                    "component": str_,
                    "limit": { "type": "integer", "minimum": 0, "description": "Uses listed per file; default 20 (counts include all)" },
                }),
                &["folder"],
            ),
            read_only(),
        ),
    ];
    list.extend(crate::library::tools::defs());
    list.extend(crate::review::tools::defs());
    list.extend(crate::review::flow::defs());
    list.extend(crate::code::tools::defs());
    list
}

fn check_schema() -> Value {
    obj(
        json!({
            "page": { "type": "string", "description": "Canvas page id; default every page" },
            "limit": { "type": "integer", "minimum": 1, "description": "How many findings to list; default 50 (the summary counts all)" },
        }),
        &[],
    )
}

/// Checks arguments against the small JSON Schema subset the tools use.
fn check_args(schema: &Value, value: &Value, at: &str) -> Vec<String> {
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::Array(t)) => t.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(t)) => vec![t.as_str()],
        _ => vec![],
    };
    let kind = match value {
        Value::Null => "null",
        Value::Array(_) => "array",
        Value::Number(_) if js::is_integer(Some(value)) => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Bool(_) => "boolean",
        Value::Object(_) => "object",
    };
    if !types.is_empty() && !types.iter().any(|t| *t == kind || (*t == "number" && kind == "integer")) {
        return vec![format!("{at}: {} 이어야 합니다", types.join(" | "))];
    }
    let mut errors = Vec::new();
    if let (Some(n), Some(min)) = (value.as_f64(), schema.get("minimum").and_then(Value::as_f64)) {
        if n < min {
            errors.push(format!("{at}: {} 이상이어야 합니다", js::num(min)));
        }
    }
    if let Value::Array(items) = value {
        if let Some(min) = schema.get("minItems").and_then(Value::as_f64) {
            if (items.len() as f64) < min {
                errors.push(format!("{at}: 항목이 {}개 이상이어야 합니다", js::num(min)));
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (i, v) in items.iter().enumerate() {
                errors.extend(check_args(item_schema, v, &format!("{at}[{i}]")));
            }
        }
    }
    if let (Value::Object(record), Some(props)) = (value, schema.get("properties").and_then(Value::as_object)) {
        for key in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !record.contains_key(key) {
                errors.push(format!("{at}.{key}: 필요합니다"));
            }
        }
        for (key, v) in js::entries(record) {
            match props.get(key) {
                Some(prop) => errors.extend(check_args(prop, v, &format!("{at}.{key}"))),
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => errors.push(format!("{at}.{key}: 알 수 없는 인자입니다")),
                None => {}
            }
        }
    }
    errors
}

/// `<prefix>-` and eight random base-36 characters, for layers sent without an id.
fn random_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut x = nanos ^ COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed) ^ u64::from(std::process::id());
    let mut out = format!("{prefix}-");
    for _ in 0..8 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(char::from_digit((x % 36) as u32, 36).unwrap_or('0'));
    }
    out
}

/// Gives every layer without an id a fresh one, so agents can send layers without inventing ids.
fn with_ids(node: &Value) -> Value {
    let Some(map) = node.as_object() else { return node.clone() };
    let mut out = map.clone();
    if !js::truthy(map.get("id")) {
        out.insert("id".into(), json!(random_id(&js::string(Some(js::nullish(map.get("type")).unwrap_or(&json!("layer")))))));
    }
    if let Some(children) = map.get("children") {
        match children.as_array() {
            Some(list) => {
                out.insert("children".into(), Value::Array(list.iter().map(with_ids).collect()));
            }
            None if children.is_null() => {
                out.shift_remove("children");
            }
            None => {}
        }
    }
    Value::Object(out)
}

/// Entries of an object (an array counts, keyed by index), in JavaScript order.
fn entries_of(v: &Value) -> Vec<(String, Value)> {
    match v {
        Value::Object(m) => js::entries(m).into_iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => vec![],
    }
}

/// Merges `changes` into `target`; `null` removes a key, and `style` is merged key by key.
fn merge(target: &mut Map<String, Value>, changes: &Value) {
    for (key, value) in entries_of(changes) {
        if key == "id" {
            continue;
        }
        if value.is_null() {
            target.shift_remove(&key);
        } else if key == "style" && (value.is_object() || value.is_array()) {
            let mut style = target.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
            for (k, v) in entries_of(&value) {
                if v.is_null() {
                    style.shift_remove(&k);
                } else {
                    style.insert(k, v);
                }
            }
            target.insert("style".into(), Value::Object(style));
        } else {
            target.insert(key, value);
        }
    }
}

fn outline(nodes: &[&Value], depth: usize, max_depth: f64, review: &std::collections::HashMap<String, &str>) -> Vec<String> {
    let mut out = Vec::new();
    for n in nodes {
        let get = |k: &str| n.get(k);
        let mut tags: Vec<String> = Vec::new();
        if js::truthy(get("component")) {
            tags.push("component".into());
        }
        if get("type").is_some_and(|t| t == "instance") {
            tags.push(format!("instance of {}", js::string(get("componentId"))));
        }
        if js::truthy(get("layout")) {
            tags.push(format!("stack {}", js::string(get("layout").and_then(|l| l.get("direction")))));
        }
        if js::truthy(get("hidden")) {
            tags.push("hidden".into());
        }
        if let Some(r) = (depth == 0).then(|| get("id").and_then(Value::as_str).and_then(|id| review.get(id))).flatten() {
            tags.push((*r).into());
        }
        if let Some(g) = get(crate::library::GENERATED).and_then(Value::as_str) {
            tags.push(format!("generated {g}"));
        }
        if let Some(bps) = get("breakpoints").and_then(Value::as_array).filter(|b| !b.is_empty()) {
            let list: Vec<String> =
                bps.iter().map(|b| format!("{} {} {}", js::string(b.get("id")), js::string(b.get("name")), js::string(b.get("width")))).collect();
            tags.push(format!("breakpoints: {}", list.join(", ")));
        }
        let text = match get("text").and_then(Value::as_str) {
            Some(t) if get("type").is_some_and(|k| k == "text") && !t.is_empty() => format!(" \"{}\"", js::slice_utf16(t, 40)),
            _ => String::new(),
        };
        let name = js::nullish(get("name")).map(|v| js::string(Some(v))).unwrap_or_default();
        let tags = if tags.is_empty() { String::new() } else { format!("  [{}]", tags.join("; ")) };
        out.push(format!(
            "{}{}  {}  {name}{text}  ({}, {}, {}×{}){tags}",
            "  ".repeat(depth),
            js::string(get("id")),
            js::string(get("type")),
            js::string(get("x")),
            js::string(get("y")),
            js::string(get("width")),
            js::string(get("height"))
        ));
        if ((depth + 1) as f64) < max_depth && js::truthy(get("children")) {
            if let Some(children) = get("children").and_then(Value::as_array) {
                out.extend(outline(&children.iter().collect::<Vec<_>>(), depth + 1, max_depth, review));
            }
        }
    }
    out
}

/// Adds what `validate` would warn about, so an agent sees it right after an edit.
fn with_warnings(text: &str, doc: &Value) -> String {
    let warnings = doc_warnings(doc);
    if warnings.is_empty() {
        text.to_string()
    } else {
        format!("{text}\n경고 {}개:\n{}", warnings.len(), warnings.join("\n"))
    }
}

/// Applies a change to a copy of the design and returns the new file text only if the result is valid.
pub(crate) fn mutate(doc: Option<&Value>, errors: &[String], change: impl FnOnce(&mut Value) -> Result<String, String>) -> Outcome {
    let Some(doc) = doc else { return fail(format!("현재 파일이 올바르지 않아 수정하지 않았습니다:\n{}", errors.join("\n"))) };
    let mut next = doc.clone();
    let message = match change(&mut next) {
        Ok(m) => m,
        Err(e) => return fail(e),
    };
    // Spec sheets of a main component this edit changed are made again (not ones a person edited).
    let refreshed = crate::library::spec::refresh(&next);
    if let Some(d) = refreshed.doc.clone() {
        next = d;
    }
    let message = match refreshed.message() {
        Some(m) => format!("{message}\n{m}"),
        None => message,
    };
    let text = js::file_text(&next);
    let checked = parse_doc(&text);
    match checked.doc {
        None => fail(format!("저장하지 않았습니다. 결과가 올바르지 않습니다:\n{}", checked.errors.join("\n"))),
        Some(valid) => {
            // A reviewed frame this edit changed is told first, so the agent tells the person.
            let touched = crate::review::touched_reviewed(doc, &valid);
            let message = if touched.is_empty() {
                message
            } else {
                format!("검토 완료 프레임이 바뀌었습니다: {}. 사람에게 다시 검토를 받으세요.\n{message}", touched.join(", "))
            };
            Outcome { text: with_warnings(&message, &valid), write: Some(text), ..Default::default() }
        }
    }
}

fn nodes_mut(d: &mut Value) -> &mut Vec<Value> {
    d.get_mut("nodes").and_then(Value::as_array_mut).expect("a valid document has nodes")
}

fn is_frame(n: Option<&Value>) -> bool {
    n.and_then(|n| n.get("type")).is_some_and(|t| t == "frame")
}

/// Runs one MCP tool against the current contents of design/page.json.
pub fn run_tool(name: &str, args: &Value, file_text: &str, ctx: &ToolContext) -> Outcome {
    let defs = tools();
    let Some(tool) = defs.iter().find(|t| t["name"] == name) else { return fail(format!("알 수 없는 도구: {name}")) };
    let a = if args.is_null() { json!({}) } else { args.clone() };
    let bad = check_args(&tool["inputSchema"], &a, "arguments");
    if !bad.is_empty() {
        return fail(format!("잘못된 인자입니다:\n{}", bad.join("\n")));
    }
    if name == "get_guide" {
        return match a.get("section").and_then(Value::as_str).map(str::trim) {
            None | Some("") => ok(guide_with_guidelines(ctx.guide, ctx.guidelines)),
            Some("list") => ok(crate::guide::outline(ctx.guide, ctx.guidelines)),
            Some(wanted) => match crate::guide::section(ctx.guide, ctx.guidelines, wanted) {
                Ok(text) => ok(text),
                Err(e) => fail(e),
            },
        };
    }
    let parsed = parse_doc(file_text);
    let doc = parsed.doc.as_ref();
    let errors = &parsed.errors;
    let arg_str = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
    let index = a.get("index").and_then(Value::as_f64).map(|i| i as usize);
    match name {
        "get_outline" => {
            let Some(doc) = doc else { return fail(errors.join("\n")) };
            let max = js::nullish(a.get("maxDepth")).and_then(Value::as_f64).unwrap_or(f64::INFINITY);
            let file = format!("file: {}", ctx.design_file);
            let has_pages = doc.get("pages").and_then(Value::as_array).is_some_and(|p| !p.is_empty());
            let review = crate::review::tools::outline_tags(doc);
            if !has_pages {
                let nodes: Vec<&Value> = doc["nodes"].as_array().map(|n| n.iter().collect()).unwrap_or_default();
                return ok(format!("{file}\n{}", outline(&nodes, 0, max, &review).join("\n")));
            }
            let mut lines = vec![file];
            for (id, page_name) in canvas_pages(doc) {
                lines.push(format!("# page {id} \"{}\"", js::string(Some(&page_name))));
                lines.extend(outline(&nodes_on_page(doc, &id), 0, max, &review));
            }
            ok(lines.join("\n"))
        }
        "get_layers" => {
            let Some(doc) = doc else { return fail(errors.join("\n")) };
            match a.get("ids").and_then(Value::as_array).filter(|ids| !ids.is_empty()) {
                None => ok(js::stringify(doc, 2)),
                Some(ids) => {
                    let found: Vec<Value> = ids
                        .iter()
                        .map(|id| {
                            let id = id.as_str().unwrap_or_default();
                            find_by_id(doc, id).cloned().unwrap_or_else(|| json!({ "id": id, "error": "not found" }))
                        })
                        .collect();
                    ok(js::stringify(&Value::Array(found), 2))
                }
            }
        }
        "add_layers" => {
            let added: Vec<Value> = a["layers"].as_array().map(|l| l.iter().map(with_ids).collect()).unwrap_or_default();
            let parent = arg_str("parentId");
            mutate(doc, errors, |d| {
                if let Some(p) = parent.as_deref().filter(|p| !p.is_empty()) {
                    if !is_frame(find_node(nodes_mut(d), p)) {
                        return Err(format!("frame \"{p}\"을 찾을 수 없습니다"));
                    }
                }
                let ids: Vec<String> = added.iter().map(|n| js::string(n.get("id"))).collect();
                insert_nodes(nodes_mut(d), parent.as_deref(), added, index);
                Ok(format!("추가함: {}", ids.join(", ")))
            })
        }
        "update_layer" => {
            let id = arg_str("id").unwrap_or_default();
            mutate(doc, errors, |d| {
                let target = find_by_id_mut(d, &id).ok_or_else(|| format!("\"{id}\"을 찾을 수 없습니다"))?;
                merge(target, &a["changes"]);
                Ok(format!("수정함: {id}"))
            })
        }
        "set_override" => {
            let target_id = arg_str("target").unwrap_or_default();
            let layer = arg_str("layerId").unwrap_or_default();
            let reset = js::truthy(a.get("reset"));
            mutate(doc, errors, |d| {
                let owner = find_by_id_mut(d, &target_id).ok_or_else(|| format!("\"{target_id}\"을 찾을 수 없습니다"))?;
                let mut overrides = owner.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default();
                if reset {
                    overrides.shift_remove(&layer);
                } else {
                    let mut entry = overrides.get(&layer).and_then(Value::as_object).cloned().unwrap_or_default();
                    merge(&mut entry, js::nullish(a.get("override")).unwrap_or(&json!({})));
                    overrides.insert(layer.clone(), Value::Object(entry));
                }
                owner.insert("overrides".into(), Value::Object(overrides));
                Ok(format!("{target_id}의 {layer} 오버라이드를 {}함", if reset { "초기화" } else { "설정" }))
            })
        }
        "move_layer" => {
            let id = arg_str("id").unwrap_or_default();
            let parent = arg_str("parentId");
            mutate(doc, errors, |d| {
                let nodes = nodes_mut(d);
                if find_node(nodes, &id).is_none() {
                    return Err(format!("레이어 \"{id}\"을 찾을 수 없습니다"));
                }
                let siblings = match parent.as_deref().filter(|p| !p.is_empty()) {
                    Some(p) => find_node(nodes, p).and_then(|n| n.get("children")).and_then(Value::as_array),
                    None => Some(&*nodes),
                };
                let Some(siblings) = siblings else { return Err(format!("frame \"{}\"을 찾을 수 없습니다", parent.as_deref().unwrap_or("null"))) };
                let at = index.unwrap_or_else(|| siblings.iter().filter(|n| !n.get("id").is_some_and(|x| x == id.as_str())).count());
                move_node(nodes, &id, parent.as_deref(), at);
                Ok(format!("이동함: {id}"))
            })
        }
        "delete_layers" => {
            let ids: Vec<String> = a["ids"].as_array().map(|l| l.iter().map(|v| js::string(Some(v))).collect()).unwrap_or_default();
            mutate(doc, errors, |d| {
                let nodes = nodes_mut(d);
                let missing: Vec<&str> = ids.iter().filter(|id| find_node(nodes, id).is_none()).map(String::as_str).collect();
                if !missing.is_empty() {
                    return Err(format!("찾을 수 없는 레이어: {}", missing.join(", ")));
                }
                remove_nodes(nodes, &ids);
                Ok(format!("삭제함: {}", ids.join(", ")))
            })
        }
        "replace_document" => mutate(doc, errors, |d| {
            if let (Some(target), Some(new)) = (d.as_object_mut(), a["document"].as_object()) {
                for (k, v) in js::entries(new) {
                    target.insert(k.clone(), v.clone());
                }
            }
            Ok("문서를 교체함".into())
        }),
        "validate" => match doc {
            None => fail(errors.join("\n")),
            Some(doc) => ok(with_warnings("문제 없음", doc)),
        },
        "check_design" | "check_accessibility" | "check_writing" => {
            let Some(doc) = doc else { return fail(errors.join("\n")) };
            let kind = match name {
                "check_design" => Kind::Design,
                "check_accessibility" => Kind::Accessibility,
                _ => Kind::Writing,
            };
            let config = check::read_config(ctx.rules);
            let page = arg_str("page");
            if let Some(p) = page.as_deref() {
                if !canvas_pages(doc).iter().any(|(id, _)| id == p) {
                    return fail(format!("캔버스 페이지 \"{p}\"을 찾을 수 없습니다"));
                }
            }
            let limit = a.get("limit").and_then(Value::as_f64).map_or(50, |l| l as usize);
            let report = check::check(doc, kind, &config, page.as_deref());
            ok(js::stringify(&check::report_json(kind, &report, &config, Some(limit)), 2))
        }
        "fix_issues" => {
            let kinds = match arg_str("kind").as_deref() {
                None => Kind::ALL.to_vec(),
                Some(k) => match Kind::parse(k) {
                    Some(kind) => vec![kind],
                    None => return fail("kind는 design, accessibility, writing 중 하나여야 합니다"),
                },
            };
            let keys: Option<Vec<String>> = a.get("keys").and_then(Value::as_array).map(|l| l.iter().map(|k| js::string(Some(k))).collect());
            let dry = js::truthy(a.get("dryRun"));
            let Some(current) = doc else { return fail(format!("현재 파일이 올바르지 않아 수정하지 않았습니다:\n{}", errors.join("\n"))) };
            let config = check::read_config(ctx.rules);
            let chosen = check::chosen_fixes(current, &kinds, &config, keys.as_deref());
            if let Some(keys) = &keys {
                let missing: Vec<&str> = keys.iter().filter(|k| !chosen.iter().any(|(c, _)| c == *k)).map(String::as_str).collect();
                if !missing.is_empty() {
                    return fail(format!("고칠 수 있는 점검 결과가 아닙니다 (다시 점검해 key를 확인하세요): {}", missing.join(", ")));
                }
            }
            if chosen.is_empty() {
                return ok("고칠 것이 없습니다");
            }
            let describe = |applied: &[check::fix::Applied]| -> String {
                let short = |v: &Option<Value>| v.as_ref().map(|v| js::slice_utf16(&js::stringify(v, 0), 80)).unwrap_or_else(|| "(없음)".into());
                let mut lines: Vec<String> = chosen
                    .iter()
                    .zip(applied)
                    .take(50)
                    .map(|((key, _), a)| match &a.skipped {
                        Some(why) => format!("- {key}: 건너뜀 ({why})"),
                        None => format!("- {key}: {} → {}", short(&a.before), short(&a.after)),
                    })
                    .collect();
                if applied.len() > 50 {
                    lines.push(format!("… 외 {}개", applied.len() - 50));
                }
                lines.join("\n")
            };
            let fixes: Vec<&check::Fix> = chosen.iter().filter_map(|(_, f)| f.fix.as_ref()).collect();
            if dry {
                let mut preview = current.clone();
                let applied = check::apply_fixes(&mut preview, &fixes);
                return ok(format!("미리보기 {}개 (저장하지 않음):\n{}", applied.iter().filter(|a| a.skipped.is_none()).count(), describe(&applied)));
            }
            mutate(doc, errors, |d| {
                let log = check::apply_fixes(d, &fixes);
                Ok(format!("고침 {}개:\n{}", log.iter().filter(|a| a.skipped.is_none()).count(), describe(&log)))
            })
        }
        "export_html" => {
            let Some(doc) = doc else { return fail(errors.join("\n")) };
            let Some(file) = ctx.export_file else { return fail("내보낼 경로가 없습니다") };
            Outcome {
                text: format!("내보냄: {file}"),
                export_html: Some(crate::export::export_html(doc, a.get("startPage").and_then(Value::as_str))),
                ..Default::default()
            }
        }
        "find_external_usages" => {
            let Some(doc) = doc else { return fail(errors.join("\n")) };
            let Some(host) = ctx.host else { return fail("이 환경에서는 다른 폴더를 읽을 수 없습니다") };
            let query = match crate::library::usages::Query::from_args(&a) {
                Ok(q) => q,
                Err(e) => return fail(e),
            };
            let designs = match host.designs_in(&arg_str("folder").unwrap_or_default()) {
                Ok(d) => d,
                Err(e) => return fail(e),
            };
            let limit = a.get("limit").and_then(Value::as_u64).map_or(20, |l| l as usize);
            match crate::library::external::external_usages(doc, &query, &designs, limit) {
                Ok(v) => ok(js::stringify(&v, 2)),
                Err(e) => fail(e),
            }
        }
        "check_site" => {
            if doc.is_none() {
                return fail(errors.join("\n"));
            }
            let Some(host) = ctx.host else { return fail("앱에 연결할 수 없는 환경입니다") };
            match host.check_site(&a) {
                Ok(v) => ok(js::stringify(&v, 2)),
                Err(e) => fail(e),
            }
        }
        _ => crate::library::tools::run(name, &a, doc, errors, ctx.rules)
            .or_else(|| crate::review::tools::run(name, &a, doc, errors, file_text, ctx.history.map(|h| h as &dyn crate::review::History)))
            .or_else(|| crate::review::flow::run(name, &a, doc, errors, ctx.host.map(|h| h as &dyn Host)))
            .or_else(|| crate::code::tools::run(name, &a, doc, errors, ctx.host.map(|h| h as &dyn Host)))
            .unwrap_or_else(|| fail(format!("알 수 없는 도구: {name}"))),
    }
}
