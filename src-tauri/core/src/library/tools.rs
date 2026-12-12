//! MCP tools for notes, usages, token renaming, and generated frames. [`crate::tools`] lists them
//! after its own and sends calls it does not know here.

use serde_json::{json, Map, Value};

use super::notes::{self, Filter, NewNote};
use super::{palette, place_generated, rename, report, spec, token_modes, usages};
use crate::js;
use crate::tools::{fail, mutate, ok, Outcome};

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn tool(name: &str, title: &str, description: &str, schema: Value, read_only: bool) -> Value {
    let mut t = Map::new();
    t.insert("name".into(), json!(name));
    t.insert("title".into(), json!(title));
    t.insert("description".into(), json!(description));
    t.insert("inputSchema".into(), schema);
    if read_only {
        t.insert("annotations".into(), json!({ "readOnlyHint": true }));
    }
    Value::Object(t)
}

/// The tool definitions.
pub fn defs() -> Vec<Value> {
    let str_ = json!({ "type": "string" });
    let page = json!({ "type": "string", "description": "Canvas page id" });
    vec![
        tool(
            "get_notes",
            "메모 보기",
            "Lists review notes people left on layers or spots of the canvas (the document's `notes`). Each note has id, layer (layer id, empty for a canvas spot), layerName, author, text, date, status (open or resolved), page, replies, and context with contextName when it is about a breakpoint or variant. Work through the open notes, then close each with resolve_note; answer a question with reply_note.",
            obj(json!({ "status": { "type": "string", "enum": ["open", "resolved", "all"], "description": "Default open" }, "page": page }), &[]),
            true,
        ),
        tool(
            "add_note",
            "메모 남기기",
            "Leaves a review note on a layer (layerId; `<instance id>::<layer id>` inside an instance) or on a spot of a canvas page (page, x, y). context names a breakpoint or variant id when the note is about the layer in that state (the editor opens it there). Use it to ask a person a question or to flag something you did not change.",
            obj(
                json!({ "text": str_, "layerId": str_, "author": { "type": "string", "description": "Who writes it; default AI" }, "page": page, "x": { "type": "number" }, "y": { "type": "number" }, "context": { "type": "string", "description": "Breakpoint or variant id the note is about" } }),
                &["text"],
            ),
            false,
        ),
        tool(
            "resolve_note",
            "메모 닫기",
            "Closes a note after you handled it. `reply` is one line saying what you changed (kept as a reply, so the person can check it).",
            obj(json!({ "id": str_, "reply": str_, "author": { "type": "string", "description": "Default AI" } }), &["id", "reply"]),
            false,
        ),
        tool(
            "reply_note",
            "메모에 답글 달기",
            "Adds a reply to a note without closing it: answer a question, ask one back, or say what you will do. Use resolve_note instead once the note is handled.",
            obj(json!({ "id": str_, "text": str_, "author": { "type": "string", "description": "Default AI" } }), &["id", "text"]),
            false,
        ),
        tool(
            "find_usages",
            "사용 현황 찾기",
            "Finds where a token, a main component, or one variant of it is used, before you change it: each use with nodeId, name, canvas page, JSON path, and the style property (via) or how a component is used (instance or swap), counts per page and per variant, and `affected`: components that contain it and how many instances those have. Give token (token id) or component (main id), optionally with variant (variant id) or values ({ \"Size\": \"Large\" }). Token palettes and spec sheets do not count.",
            obj(
                json!({ "token": str_, "component": str_, "variant": str_, "values": { "type": "object", "additionalProperties": { "type": "string" } }, "partial": { "type": "boolean", "description": "With values: match every variant that has these values, leaving the other properties free (default fills them with the main's values)" }, "limit": { "type": "integer", "minimum": 0, "description": "How many uses to list; default 100 (counts include all)" } }),
                &[],
            ),
            true,
        ),
        tool(
            "find_unused",
            "안 쓰는 것 찾기",
            "Lists tokens no layer or token uses, main components without instances, and variants no instance shows, hovers to, or reaches through its interactions. Check with find_usages before deleting anything.",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "rename_token",
            "토큰 이름 바꾸기",
            "Renames a token's id (and optionally its name) and rewrites every var(--token-<id>) in the document. Use dryRun to list the changes first.",
            obj(json!({ "from": str_, "to": str_, "name": { "type": "string", "description": "New display name" }, "dryRun": { "type": "boolean" } }), &["from", "to"]),
            false,
        ),
        tool(
            "make_token_palette",
            "토큰 팔레트 만들기",
            "Puts a frame showing every token on the canvas (id token-palette): color swatches bound to their tokens, number tokens as bars or corners, string tokens as samples. Running it again replaces the frame in place. It is not a site page.",
            obj(json!({ "page": page }), &[]),
            false,
        ),
        tool(
            "get_component_spec",
            "컴포넌트 스펙 보기",
            "Returns the spec of a main component (id or name), read from the design: variant axes and values, variants and what each changes, properties (text, boolean, swap, slot) with defaults, parts, tokens each part is bound to, values written by hand, size and layout, states (pressed, disabled, hover, focus, selected, loading), a checklist (contrast in every variant, pressed area, pressed and disabled states, token use; each ok, warn, fail, unknown, or n/a), behavior, and how many instances use it. format markdown or yaml gives the same as a document.",
            obj(json!({ "id": str_, "format": { "type": "string", "enum": ["json", "markdown", "yaml"] } }), &["id"]),
            true,
        ),
        tool(
            "make_spec_sheet",
            "스펙 시트 만들기",
            "Puts a spec sheet frame for a main component on the canvas (id spec-<component id>): every variant as a real instance, then properties, size and layout, tokens, states, and the checklist. Running it again replaces it. When the main component or its tokens change later, every edit tool makes the sheet again on its own, unless a person edited the sheet (then it says so and leaves it). It is not a site page.",
            obj(json!({ "id": str_, "page": page }), &["id"]),
            false,
        ),
        tool(
            "report_design_system",
            "디자인 시스템 현황",
            "Sums up the design system in one answer: tokens (total, by kind, used, unused), main components (used, unused, unused variants, layers copied from a component instead of used as an instance), token coverage of the whole design, error/warning/info counts of check_design, check_accessibility, and check_writing, and open notes. format text gives a few lines. It runs every check, so on a large design it takes a few seconds.",
            obj(json!({ "format": { "type": "string", "enum": ["json", "text"] } }), &[]),
            true,
        ),
        tool(
            "get_tokens",
            "토큰과 모드 보기",
            "Lists design values (tokens) with their collections and modes: each collection (id, name, modes, the shown mode, media queries that turn a mode on in the exported site) and each token's value in every mode of its collection (ownModes are the modes with their own value; the rest show the first mode's value). A document without tokenCollections has one collection, color, with light and dark (theme picks it). Bind a style value with var(--token-<id>).",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "set_token",
            "토큰 만들기·고치기",
            "Adds or changes a token. Give id; for a new one also kind (color, number in px, string) and value. collection puts it in a collection (default color). values sets other modes by name ({ \"dark\": \"#111\" }, { \"large\": 20 }); null removes a mode's own value. With extension (an extended collection's id), values are that extension's overrides of the token (null goes back to the parent's value). delete: true removes the token (check find_usages first).",
            obj(
                json!({ "id": str_, "name": str_, "kind": { "type": "string", "enum": ["color", "number", "string"] }, "collection": str_, "value": {}, "values": { "type": "object", "additionalProperties": {} }, "extension": str_, "unit": { "type": "string", "enum": ["px", ""] }, "delete": { "type": "boolean" } }),
                &["id"],
            ),
            false,
        ),
        tool(
            "set_collection",
            "토큰 컬렉션 만들기·고치기",
            "Adds or changes a token collection and its modes, such as { id: \"text\", name: \"글자 배율\", modes: [\"default\", \"large\"] } or { id: \"motion\", modes: [\"default\", \"reduced\"], media: { \"reduced\": \"(prefers-reduced-motion: reduce)\" } }. The first mode is each token's value. media turns a mode on in the exported site when the query matches. Removing a mode removes its values; delete: true removes an empty collection. extends: \"<collection id>\" makes an extended collection (as in Figma): it has that collection's modes and tokens and only overrides values (set_token with extension), picked with select_modes({ \"<extension id>\": \"<mode>\" | \"\" }). viewport: { \"base\": 0, \"md\": 768 } makes a viewport-width collection whose mode follows the frame or window width (\"breakpoints\" takes the starts from the document's breakpoint widths). fontScale: { \"default\": 1, \"large\": 1.3 } marks a 글자 배율 collection: the text checks render every mode, scaling font sizes not bound to its tokens by that factor. null removes viewport or fontScale.",
            obj(
                json!({ "id": str_, "name": str_, "modes": { "type": "array", "items": str_, "minItems": 1 }, "media": { "type": "object", "additionalProperties": {} }, "extends": str_, "viewport": {}, "fontScale": {}, "delete": { "type": "boolean" } }),
                &["id"],
            ),
            false,
        ),
        tool(
            "select_modes",
            "보이는 모드 고르기",
            "Picks the mode the canvas, the preview, and checks show for collections, such as { \"color\": \"dark\", \"text\": \"large\" }. color is stored as theme. An extended collection's id picks that extension for its parent (its value is a mode of the parent, or \"\"); null for a collection id takes its extension off.",
            obj(json!({ "modes": { "type": "object", "additionalProperties": { "type": ["string", "null"] } } }), &["modes"]),
            false,
        ),
    ]
}

/// Runs one of these tools, or `None` when the name is not one of them.
pub fn run(name: &str, a: &Value, doc: Option<&Value>, errors: &[String], rules: Option<&str>) -> Option<Outcome> {
    let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
    let read = |f: &dyn Fn(&Value) -> Result<Value, String>| -> Outcome {
        match doc {
            None => fail(errors.join("\n")),
            Some(d) => match f(d) {
                Ok(Value::String(text)) => ok(text),
                Ok(v) => ok(js::stringify(&v, 2)),
                Err(e) => fail(e),
            },
        }
    };
    Some(match name {
        "reply_note" => {
            let id = s("id").unwrap_or_default();
            let now = notes::now_iso();
            mutate(doc, errors, |d| {
                notes::reply(d, &id, &s("author").unwrap_or_default(), &s("text").unwrap_or_default(), &now)
                    .map(|_| format!("답글을 남김: {id} (메모는 열려 있어요)"))
            })
        }
        "report_design_system" => read(&|d| {
            let r = report::report(d, rules);
            Ok(if a.get("format").and_then(Value::as_str) == Some("text") { json!(report::text(&r)) } else { r })
        }),
        "get_notes" => read(&|d| {
            let filter = Filter::parse(a.get("status").and_then(Value::as_str))?;
            Ok(notes::list(d, filter, a.get("page").and_then(Value::as_str)))
        }),
        "add_note" => {
            let note = NewNote {
                layer: s("layerId").unwrap_or_default(),
                text: s("text").unwrap_or_default(),
                author: s("author").unwrap_or_default(),
                page: s("page"),
                x: a.get("x").and_then(Value::as_f64),
                y: a.get("y").and_then(Value::as_f64),
                context: s("context"),
            };
            let now = notes::now_iso();
            mutate(doc, errors, |d| notes::add(d, note, &now).map(|id| format!("메모를 남김: {id}")))
        }
        "resolve_note" => {
            let id = s("id").unwrap_or_default();
            let reply = s("reply").unwrap_or_default();
            if reply.trim().is_empty() {
                return Some(fail("reply에 고친 내용을 한 줄로 적어 주세요"));
            }
            let now = notes::now_iso();
            mutate(doc, errors, |d| notes::resolve(d, &id, Some(&reply), &s("author").unwrap_or_default(), &now).map(|_| format!("메모를 닫음: {id}")))
        }
        "find_usages" => read(&|d| usages::find(d, &usages::Query::from_args(a)?, Some(a.get("limit").and_then(Value::as_u64).map_or(100, |l| l as usize)))),
        "find_unused" => read(&|d| Ok(usages::unused(d))),
        "rename_token" => {
            let Some(d) = doc else { return Some(fail(errors.join("\n"))) };
            let (from, to) = (s("from").unwrap_or_default(), s("to").unwrap_or_default());
            let renamed = match rename::rename_token(d, &from, &to, s("name").as_deref()) {
                Ok(r) => r,
                Err(e) => return Some(fail(e)),
            };
            let lines: Vec<String> =
                renamed.changes.iter().take(50).map(|(p, b, a)| format!("- {p}: {} → {}", js::stringify(b, 0), js::stringify(a, 0))).collect();
            let more = if renamed.changes.len() > 50 { format!("\n… 외 {}개", renamed.changes.len() - 50) } else { String::new() };
            let list = format!("{}{more}", lines.join("\n"));
            if js::truthy(a.get("dryRun")) {
                ok(format!("미리보기 {}곳 (저장하지 않음):\n{list}", renamed.changes.len()))
            } else {
                let count = renamed.changes.len();
                mutate(doc, errors, move |next| {
                    *next = renamed.doc;
                    Ok(format!("토큰 {from} → {to}, {count}곳을 바꿈:\n{list}"))
                })
            }
        }
        "make_token_palette" | "make_spec_sheet" => {
            let made = match doc {
                None => return Some(fail(errors.join("\n"))),
                Some(d) if name == "make_token_palette" => palette::make(d, s("page").as_deref()),
                Some(d) => spec::sheet(d, &s("id").unwrap_or_default(), s("page").as_deref()),
            };
            let (frame, _) = match made {
                Ok(f) => f,
                Err(e) => return Some(fail(e)),
            };
            mutate(doc, errors, move |next| {
                let id = js::string(frame.get("id"));
                let page = js::string(frame.get("page"));
                let replaced = place_generated(next, frame);
                Ok(format!("{} {id}{}", if replaced { "다시 만듦:" } else { "만듦:" }, if page.is_empty() { String::new() } else { format!(" (page {page})") }))
            })
        }
        "get_component_spec" => {
            let format = a.get("format").and_then(Value::as_str).unwrap_or("json");
            match doc {
                None => fail(errors.join("\n")),
                Some(d) => match spec::component_spec(d, &s("id").unwrap_or_default()) {
                    Ok(v) if format == "markdown" => ok(spec::markdown(&v)),
                    Ok(v) if format == "yaml" => ok(spec::yaml(&v)),
                    Ok(v) => ok(js::stringify(&v, 2)),
                    Err(e) => fail(e),
                },
            }
        }
        "get_tokens" => read(&|d| Ok(token_modes::list(d))),
        "set_token" => mutate(doc, errors, |d| token_modes::set_token(d, a)),
        "set_collection" => mutate(doc, errors, |d| token_modes::set_collection(d, a)),
        "select_modes" => {
            let picks = a.get("modes").and_then(Value::as_object).cloned().unwrap_or_default();
            mutate(doc, errors, |d| token_modes::select(d, &picks))
        }
        _ => return None,
    })
}
