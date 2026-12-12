//! MCP tools for working together on a design: picture differences (`diff_image`), branches
//! (`list_branches`, `create_branch`, `switch_branch`, `merge_branch`, `update_branch`), review
//! requests and approvals (`request_review`, `decide_review`, `get_reviews`), and design values
//! as DTCG files (`export_tokens`, `import_tokens`). [`crate::tools`] lists them and sends calls here.

use serde_json::{json, Map, Value};

use super::branch::{self, Branches};
use super::requests;
use crate::js;
use crate::library::dtcg;
use crate::library::notes::now_iso;
use crate::tools::{fail, mutate, ok, Host, Outcome};
use crate::validate::parse_doc;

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

pub fn defs() -> Vec<Value> {
    let str_ = json!({ "type": "string" });
    let by = json!({ "type": "string", "description": "The person's name (or the agent's) recorded with it" });
    vec![
        tool(
            "diff_image",
            "프레임 그림 비교",
            "Returns a PNG of one top-level frame before and after, with the changed pixels in red beside them (전 | 후 | 차이), and how many pixels changed and where. from and to are version ids from list_versions or \"current\" (to defaults to current). The pictures are drawn by the open Michelangelo app (it must be open on this project, as for check_site); the comparison follows pixelmatch (YIQ, threshold 0.1). Use it to see what an edit did to a screen.",
            obj(
                json!({ "frame": str_, "from": str_, "to": str_, "threshold": { "type": "number", "minimum": 0, "maximum": 1, "description": "Default 0.1; lower counts fainter changes" }, "maxSize": { "type": "integer", "minimum": 64, "maximum": 2048, "description": "Longest side of each picture; default 800" } }),
                &["frame", "from"],
            ),
            true,
        ),
        tool(
            "list_branches",
            "브랜치 목록",
            "Lists the design's branches (design/.branches): which one is open (current; main is the design itself), each branch's id, name, who made it and when, and status (active, merged, archived).",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "create_branch",
            "브랜치 만들기",
            "Makes a branch from main as it is now and opens it: design/page.json then holds the branch, so every tool and the open app edit the branch until switch_branch goes back to main. Main is kept unchanged meanwhile. Only from main.",
            obj(json!({ "name": str_, "by": by }), &["name"]),
            false,
        ),
        tool(
            "switch_branch",
            "브랜치 바꾸기",
            "Puts away the open design (main or a branch) and opens another: id from list_branches, or \"main\".",
            obj(json!({ "id": str_ }), &["id"]),
            false,
        ),
        tool(
            "merge_branch",
            "브랜치 병합",
            "Merges a branch into main, unit by unit (a top-level layer with everything in it, a token, a collection, a page, a note, a review, a top-level field) against the design the branch started from. Units only the branch changed come in; units both changed are conflicts: give resolve { \"<key>\": \"main\" | \"branch\" } for each (dryRun lists them first). Main is kept as a version first (브랜치 병합 전); afterwards main is open and the branch is marked merged. Says so when the branch's review is not approved.",
            obj(
                json!({ "id": str_, "resolve": { "type": "object", "additionalProperties": { "type": "string", "enum": ["main", "branch"] } }, "dryRun": { "type": "boolean" }, "by": by }),
                &["id"],
            ),
            false,
        ),
        tool(
            "update_branch",
            "브랜치를 메인에 맞추기",
            "Brings main's changes since the branch started into the branch (Figma's update from main), unit by unit; conflicts as in merge_branch, where \"branch\" keeps the branch's version.",
            obj(json!({ "id": str_, "resolve": { "type": "object", "additionalProperties": { "type": "string", "enum": ["main", "branch"] } }, "dryRun": { "type": "boolean" } }), &["id"]),
            false,
        ),
        tool(
            "request_review",
            "검토 요청",
            "Asks people to review top-level frames (frames) or the open branch (branch), naming reviewers. Stored in the document's reviews with who asked and when. With id, asks again after changes were requested.",
            obj(
                json!({ "id": str_, "title": str_, "frames": { "type": "array", "items": str_ }, "branch": str_, "reviewers": { "type": "array", "items": str_ }, "message": str_, "by": by }),
                &["by"],
            ),
            false,
        ),
        tool(
            "decide_review",
            "검토 결정",
            "Records a reviewer's decision on a review request: approve, changes (asks for changes), or closed, with a comment; who and when are kept in its history. When every named reviewer approved, the review is approved and its frames are marked 검토 완료 with readyBy. Only record a person's own decision.",
            obj(json!({ "id": str_, "decision": { "type": "string", "enum": ["approve", "changes", "closed"] }, "by": by, "comment": str_ }), &["id", "decision", "by"]),
            false,
        ),
        tool(
            "get_reviews",
            "검토 요청 목록",
            "Lists review requests with status (open, approved, changes, closed), reviewers, and the history of decisions (by, at, decision, comment); changedSinceApproval says an approved frame changed afterwards.",
            obj(json!({ "status": { "type": "string", "enum": requests::STATUSES } }), &[]),
            true,
        ),
        tool(
            "export_tokens",
            "토큰 DTCG로 내보내기",
            "Writes the design values as a W3C DTCG 2025.10 file: a group per collection, $type and $value in the standard shapes (color objects, dimension { value, unit: \"px\" }, aliases \"{collection.id}\"), extended collections as groups with $extends, and the other modes and this app's details under $extensions[\"app.michelangelo\"], so import_tokens brings it back unchanged. path (relative to the project, such as design/tokens.tokens.json) writes the file; without it the JSON is returned.",
            obj(json!({ "path": str_ }), &[]),
            false,
        ),
        tool(
            "import_tokens",
            "토큰 DTCG에서 가져오기",
            "Reads a DTCG file (this app's, Figma's, Tokens Studio's, Style Dictionary's) into the design values: path (relative to the project) or json. Tokens with the same id are replaced and new ones added; replace: true also removes tokens not in the file. Composite types (shadow, typography, …) are skipped with a reason. dryRun lists what would change.",
            obj(json!({ "path": str_, "json": {}, "replace": { "type": "boolean" }, "dryRun": { "type": "boolean" } }), &[]),
            false,
        ),
    ]
}

fn texts_doc(text: &str, what: &str) -> Result<Value, String> {
    let parsed = parse_doc(text);
    parsed.doc.ok_or_else(|| format!("{what}을 읽을 수 없습니다: {}", parsed.errors.join("\n")))
}

fn resolve_of(a: &Value) -> impl Fn(&str) -> Option<String> + '_ {
    move |k: &str| a.get("resolve").and_then(|r| r.get(k)).and_then(Value::as_str).map(str::to_string)
}

fn conflict_text(m: &branch::Merged, how: &str) -> String {
    let mut lines = vec![format!(
        "충돌 {}개 중 {}개를 고르지 않아 {how}하지 않았습니다. resolve에 \"main\" 또는 \"branch\"를 주세요:",
        m.conflicts.len(),
        m.unresolved.len()
    )];
    for c in m.conflicts.iter().filter(|c| m.unresolved.contains(&c.key)) {
        lines.push(format!("- {} ({})\n    메인: {}\n    브랜치: {}", c.key, c.name, c.main_changes.join(", "), c.branch_changes.join(", ")));
    }
    lines.join("\n")
}

pub fn merge_branch(b: &dyn Branches, a: &Value, update: bool) -> Result<String, String> {
    let id = a.get("id").and_then(Value::as_str).unwrap_or_default();
    let (base, main, branch) = b.texts(id)?;
    let (bd, md, rd) = (texts_doc(&base, "브랜치 시작점")?, texts_doc(&main, "메인")?, texts_doc(&branch, "브랜치")?);
    // Updating from main is the same merge with the sides swapped: main's changes come into the branch.
    let m = if update {
        branch::merge(&bd, &rd, &md, &|k| resolve_of(a)(k).map(|c| if c == "main" { "branch".into() } else { "main".into() }))
    } else {
        branch::merge(&bd, &md, &rd, &resolve_of(a))
    };
    let dry = js::truthy(a.get("dryRun"));
    if dry {
        return Ok(js::stringify(&m.report(), 2));
    }
    if !m.unresolved.is_empty() {
        return Err(conflict_text(&m, if update { "맞추기" } else { "병합" }));
    }
    let text = js::file_text(&m.doc);
    let checked = parse_doc(&text);
    if checked.doc.is_none() {
        return Err(format!("병합한 결과가 올바르지 않아 저장하지 않았습니다:\n{}", checked.errors.join("\n")));
    }
    if update {
        b.finish_update(id, &text, &main)?;
        return Ok(format!("브랜치 {id}에 메인의 바뀐 것을 가져옴: {}개 (충돌 {}개)", m.from_branch.len(), m.conflicts.len()));
    }
    let unapproved = rd
        .get("reviews")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| r.get("branch").is_some_and(|x| x == id))
        .any(|r| r.get("status").is_none_or(|s| s != "approved"));
    let by = a.get("by").and_then(Value::as_str).unwrap_or("에이전트");
    b.finish_merge(id, &text, by)?;
    let mut line = format!(
        "브랜치 {id}을 메인에 병합함: 브랜치에서 {}개 (충돌 {}개). 지금 열린 것은 메인입니다. 병합 전 메인은 버전 목록에 있습니다.",
        m.from_branch.len(),
        m.conflicts.len()
    );
    if unapproved {
        line = format!("주의: 이 브랜치의 검토 요청이 아직 승인되지 않았습니다.\n{line}");
    }
    Ok(line)
}

/// Runs one of these tools, or `None` when the name is not one of them.
pub fn run(name: &str, a: &Value, doc: Option<&Value>, errors: &[String], host: Option<&dyn Host>) -> Option<Outcome> {
    let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
    let done = |r: Result<String, String>| match r {
        Ok(t) => ok(t),
        Err(e) => fail(e),
    };
    let branches = || host.and_then(|h| h.branches()).ok_or("브랜치를 쓸 수 없습니다 (작업 폴더가 없습니다)".to_string());
    Some(match name {
        "diff_image" => {
            if doc.is_none() {
                return Some(fail(errors.join("\n")));
            }
            let Some(h) = host else { return Some(fail("앱에 연결할 수 없는 환경입니다")) };
            let threshold = a.get("threshold").and_then(Value::as_f64).unwrap_or(0.1);
            match h.render_frames(a).and_then(|(before, after)| super::image::compare_png(&before, &after, threshold)) {
                Ok((png, mut summary)) => {
                    summary["frame"] = json!(s("frame"));
                    summary["from"] = json!(s("from"));
                    summary["to"] = json!(s("to").unwrap_or_else(|| "current".into()));
                    Outcome { text: js::stringify(&summary, 2), image: Some(png), ..Default::default() }
                }
                Err(e) => fail(e),
            }
        }
        "list_branches" => done(branches().and_then(|b| b.state()).map(|v| js::stringify(&v, 2))),
        "create_branch" => {
            if doc.is_none() {
                return Some(fail(errors.join("\n")));
            }
            let by = s("by").unwrap_or_else(|| "에이전트".into());
            done(branches().and_then(|b| b.create(s("name").unwrap_or_default().trim(), &by)).map(|e| {
                format!(
                    "브랜치를 만들고 열었습니다: {} ({}). 이제 편집은 이 브랜치에 들어갑니다. 메인으로 돌아가려면 switch_branch({{ id: \"main\" }}).",
                    js::string(e.get("name")),
                    js::string(e.get("id"))
                )
            }))
        }
        "switch_branch" => done(branches().and_then(|b| b.switch(&s("id").unwrap_or_default()))),
        "merge_branch" | "update_branch" => done(branches().and_then(|b| merge_branch(b, a, name == "update_branch"))),
        "request_review" => {
            let now = now_iso();
            mutate(doc, errors, |d| requests::request(d, a, &now))
        }
        "decide_review" => {
            let now = now_iso();
            let (id, decision, by) = (s("id").unwrap_or_default(), s("decision").unwrap_or_default(), s("by").unwrap_or_default());
            mutate(doc, errors, |d| requests::decide(d, &id, &decision, &by, s("comment").as_deref(), &now))
        }
        "get_reviews" => match doc {
            None => fail(errors.join("\n")),
            Some(d) => ok(js::stringify(&requests::overview(d, s("status").as_deref()), 2)),
        },
        "export_tokens" => match doc {
            None => fail(errors.join("\n")),
            Some(d) => {
                let text = format!("{}\n", js::stringify(&dtcg::export(d), 2));
                let count = d.get("tokens").and_then(Value::as_array).map_or(0, Vec::len);
                match s("path").filter(|p| !p.trim().is_empty()) {
                    Some(p) => Outcome { text: format!("DTCG로 내보냄: {p} (토큰 {count}개)"), file: Some((p, text)), ..Default::default() },
                    None => ok(text),
                }
            }
        },
        "import_tokens" => {
            let file: Result<Value, String> = match (a.get("json"), s("path")) {
                (Some(Value::String(t)), _) => crate::validate::parse_json(t),
                (Some(v), _) if v.is_object() => Ok(v.clone()),
                (_, Some(p)) => {
                    host.ok_or("파일을 읽을 수 없는 환경입니다".to_string()).and_then(|h| h.read_text(&p)).and_then(|t| crate::validate::parse_json(&t))
                }
                _ => Err("path 또는 json을 주세요".into()),
            };
            let file = match file {
                Ok(f) => f,
                Err(e) => return Some(fail(format!("DTCG 파일을 읽을 수 없습니다: {e}"))),
            };
            let replace = js::truthy(a.get("replace"));
            if js::truthy(a.get("dryRun")) {
                return Some(match doc.map(|d| dtcg::import(d, &file, replace)) {
                    None => fail(errors.join("\n")),
                    Some(Ok(r)) => ok(format!("미리보기 (저장하지 않음)\n{}", r.summary())),
                    Some(Err(e)) => fail(e),
                });
            }
            mutate(doc, errors, |d| {
                let r = dtcg::import(d, &file, replace)?;
                *d = r.doc.clone();
                Ok(r.summary())
            })
        }
        _ => return None,
    })
}
