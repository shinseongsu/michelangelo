//! Review requests and who approved what (검토 요청·승인 기록), in the document's `reviews`:
//!
//! ```json
//! "reviews": [{ "id": "review-1", "title": "홈 시안", "frames": ["home"], "branch": "b-…",
//!   "requestedBy": "신성수", "requestedAt": "…", "reviewers": ["디자인 리드"], "message": "…",
//!   "status": "approved", "history": [{ "by": "디자인 리드", "at": "…", "decision": "approve", "comment": "좋아요" }] }]
//! ```
//!
//! As in Figma's branch review, a reviewer approves or asks for changes, with a comment; each decision
//! stays in `history` with who and when. The status follows each reviewer's latest decision: changes
//! asked by anyone → `changes`, every named reviewer approved (or anyone, when none are named) →
//! `approved`, else `open`. Asking again after changes puts it back to `open`. Approving a review of
//! frames marks those frames 검토 완료 (`status: "ready"`, with `readyBy`), so the 변경됨 mark works
//! as before; a review whose frames changed after approval says so (`changedSinceApproval`).

use serde_json::{json, Map, Value};

use crate::js;

pub const STATUSES: [&str; 4] = ["open", "approved", "changes", "closed"];
const DECISIONS: [&str; 4] = ["approve", "changes", "requested", "closed"];

fn list(doc: &Value) -> Vec<Value> {
    doc.get("reviews").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn status_of(r: &Map<String, Value>) -> &'static str {
    let reviewers: Vec<String> = r.get("reviewers").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let mut latest: Vec<(String, String)> = Vec::new();
    for h in r.get("history").and_then(Value::as_array).into_iter().flatten() {
        let d = js::string(h.get("decision"));
        if d == "closed" {
            return "closed";
        }
        if d == "requested" {
            latest.clear();
            continue;
        }
        let by = js::string(h.get("by"));
        latest.retain(|(b, _)| *b != by);
        latest.push((by, d));
    }
    if latest.iter().any(|(_, d)| d == "changes") {
        return "changes";
    }
    let approved = |who: &str| latest.iter().any(|(b, d)| b == who && d == "approve");
    let done = if reviewers.is_empty() { latest.iter().any(|(_, d)| d == "approve") } else { reviewers.iter().all(|r| approved(r)) };
    if done {
        "approved"
    } else {
        "open"
    }
}

/// Asks for a review (`title`, `frames`, `branch`, `reviewers`, `message`, `by`), or asks again (`id`).
pub fn request(doc: &mut Value, args: &Value, now: &str) -> Result<String, String> {
    let by = args.get("by").and_then(Value::as_str).filter(|b| !b.trim().is_empty()).ok_or("by에 요청하는 사람 이름을 주세요")?.to_string();
    let mut reviews = list(doc);
    if let Some(id) = args.get("id").and_then(Value::as_str) {
        let r = reviews
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .find(|r| r.get("id").is_some_and(|x| x == id))
            .ok_or_else(|| format!("검토 요청 \"{id}\"이 없습니다"))?;
        let mut history = r.get("history").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut event = json!({ "by": by, "at": now, "decision": "requested" });
        if let Some(m) = args.get("message").and_then(Value::as_str) {
            event["comment"] = json!(m);
        }
        history.push(event);
        r.insert("history".into(), Value::Array(history));
        r.insert("status".into(), json!(status_of(r)));
        doc["reviews"] = Value::Array(reviews);
        return Ok(format!("검토를 다시 요청함: {id}"));
    }
    let frames: Vec<String> = args.get("frames").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let tops: Vec<String> = doc
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|n| n.get("type").is_some_and(|t| t == "frame"))
        .map(|n| js::string(n.get("id")))
        .collect();
    if let Some(bad) = frames.iter().find(|f| !tops.contains(f)) {
        return Err(format!("맨 위 프레임 \"{bad}\"을 찾을 수 없습니다"));
    }
    let branch = args.get("branch").and_then(Value::as_str);
    if frames.is_empty() && branch.is_none() {
        return Err("frames(검토할 맨 위 프레임 id) 또는 branch를 주세요".into());
    }
    let mut n = reviews.len() + 1;
    while reviews.iter().any(|r| r.get("id").is_some_and(|x| *x == format!("review-{n}"))) {
        n += 1;
    }
    let id = format!("review-{n}");
    let mut r = Map::new();
    r.insert("id".into(), json!(id));
    let title = args.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
        if frames.is_empty() {
            "브랜치 검토".into()
        } else {
            format!("{} 검토", frames.join(", "))
        }
    });
    r.insert("title".into(), json!(title));
    if !frames.is_empty() {
        r.insert("frames".into(), json!(frames));
    }
    if let Some(b) = branch {
        r.insert("branch".into(), json!(b));
    }
    r.insert("requestedBy".into(), json!(by));
    r.insert("requestedAt".into(), json!(now));
    r.insert("reviewers".into(), args.get("reviewers").cloned().filter(Value::is_array).unwrap_or_else(|| json!([])));
    if let Some(m) = args.get("message").and_then(Value::as_str) {
        r.insert("message".into(), json!(m));
    }
    r.insert("status".into(), json!("open"));
    r.insert("history".into(), json!([]));
    reviews.push(Value::Object(r));
    doc["reviews"] = Value::Array(reviews);
    Ok(format!("검토를 요청함: {id}"))
}

/// Records a reviewer's decision (`approve`, `changes`, or `closed`) with a comment.
pub fn decide(doc: &mut Value, id: &str, decision: &str, by: &str, comment: Option<&str>, now: &str) -> Result<String, String> {
    if !["approve", "changes", "closed"].contains(&decision) {
        return Err("decision은 approve, changes, closed 중 하나입니다".into());
    }
    if by.trim().is_empty() {
        return Err("by에 검토하는 사람 이름을 주세요".into());
    }
    let mut reviews = list(doc);
    let r = reviews
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|r| r.get("id").is_some_and(|x| x == id))
        .ok_or_else(|| format!("검토 요청 \"{id}\"이 없습니다"))?;
    let mut history = r.get("history").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut event = json!({ "by": by, "at": now, "decision": decision });
    if let Some(c) = comment.filter(|c| !c.trim().is_empty()) {
        event["comment"] = json!(c);
    }
    history.push(event);
    r.insert("history".into(), Value::Array(history));
    let status = status_of(r);
    r.insert("status".into(), json!(status));
    let frames: Vec<String> = r.get("frames").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    doc["reviews"] = Value::Array(reviews);
    let mut line = format!("검토 {id}: {} ({by}) → {}", label(decision), label(status));
    if status == "approved" {
        for f in &frames {
            super::mark(doc, f, true, now)?;
            if let Some(n) =
                doc.get_mut("nodes").and_then(Value::as_array_mut).and_then(|l| l.iter_mut().find(|n| n.get("id").is_some_and(|x| x == f.as_str())))
            {
                n["readyBy"] = json!(by);
            }
        }
        if !frames.is_empty() {
            line.push_str(&format!("\n검토 완료로 표시한 프레임: {}", frames.join(", ")));
        }
    }
    Ok(line)
}

pub fn label(s: &str) -> &'static str {
    match s {
        "approve" => "승인",
        "approved" => "승인됨",
        "changes" => "수정 요청",
        "requested" => "다시 요청",
        "closed" => "닫힘",
        _ => "검토 중",
    }
}

/// Reviews with their frames' names and whether an approved one changed since.
pub fn overview(doc: &Value, status: Option<&str>) -> Value {
    let reviewed = super::reviewed(doc);
    let items: Vec<Value> = list(doc)
        .into_iter()
        .filter(|r| status.is_none_or(|s| r.get("status").is_some_and(|x| x == s)))
        .map(|mut r| {
            let frames: Vec<String> = r.get("frames").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            let changed = r.get("status").is_some_and(|s| s == "approved") && frames.iter().any(|f| reviewed.iter().any(|x| x.id == *f && x.changed));
            r["changedSinceApproval"] = json!(changed);
            r
        })
        .collect();
    json!({ "reviews": items })
}

/// Problems with `reviews`.
pub fn errors(doc: &Map<String, Value>) -> Vec<String> {
    let Some(v) = doc.get("reviews") else { return vec![] };
    let Some(list) = v.as_array() else { return vec!["reviews: 배열이어야 합니다".into()] };
    let mut out = Vec::new();
    for (i, r) in list.iter().enumerate() {
        let at = format!("reviews[{i}]");
        if !r.get("id").is_some_and(Value::is_string) {
            out.push(format!("{at}.id: 문자열이 필요합니다"));
        }
        if !r.get("status").and_then(Value::as_str).is_some_and(|s| STATUSES.contains(&s)) {
            out.push(format!("{at}.status: {} 중 하나여야 합니다", STATUSES.join(", ")));
        }
        for (j, h) in r.get("history").and_then(Value::as_array).into_iter().flatten().enumerate() {
            if !h.get("decision").and_then(Value::as_str).is_some_and(|d| DECISIONS.contains(&d)) || !h.get("by").is_some_and(Value::is_string) {
                out.push(format!("{at}.history[{j}]: by(이름)와 decision({})이 필요합니다", DECISIONS.join(", ")));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approvals_are_recorded_and_mark_frames() {
        let mut doc = json!({ "version": 2, "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 10, "height": 10 }] });
        request(&mut doc, &json!({ "frames": ["home"], "reviewers": ["리드", "PM"], "by": "디자이너" }), "t1").unwrap();
        decide(&mut doc, "review-1", "approve", "리드", Some("좋아요"), "t2").unwrap();
        assert_eq!(doc["reviews"][0]["status"], "open", "one of two approved");
        decide(&mut doc, "review-1", "changes", "PM", Some("문구"), "t3").unwrap();
        assert_eq!(doc["reviews"][0]["status"], "changes");
        request(&mut doc, &json!({ "id": "review-1", "by": "디자이너" }), "t4").unwrap();
        assert_eq!(doc["reviews"][0]["status"], "open");
        decide(&mut doc, "review-1", "approve", "PM", None, "t5").unwrap();
        decide(&mut doc, "review-1", "approve", "리드", None, "t6").unwrap();
        assert_eq!(doc["reviews"][0]["status"], "approved");
        assert_eq!(doc["nodes"][0]["status"], "ready");
        assert_eq!(doc["nodes"][0]["readyBy"], "리드");
        assert_eq!(doc["reviews"][0]["history"].as_array().unwrap().len(), 5);
        doc["nodes"][0]["width"] = json!(20);
        assert_eq!(overview(&doc, None)["reviews"][0]["changedSinceApproval"], true);
        assert!(errors(doc.as_object().unwrap()).is_empty());
    }
}
