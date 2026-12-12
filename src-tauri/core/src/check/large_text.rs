//! 큰 글씨 점검 tied to the 글자 배율 collection (a token collection with `fontScale`, such as
//! `{ "default": 1, "large": 1.3 }`). In each larger mode:
//!
//! - `text-scale-fixed`: text whose size is written in px (or bound to a token outside the
//!   collection) stays the same size in the exported site when a person picks the larger mode
//!   (WCAG 1.4.4 Resize text). Its fix is binding the size to a token of the collection.
//! - `large-text-clip`: text in a box of fixed height that will likely not fit at the larger size.
//!   The file does not store how lines wrap, so this is an estimate from the copy's length (Hangul
//!   one em per letter, Latin about half); the 문구 tab of the editor renders every mode of the
//!   collection on the canvas and measures what really overflows or is clipped.
//!
//! Contrast keeps the base sizes, which ask for more contrast (4.5:1) than large text (3:1).

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::walk::Loc;
use super::{display_name, short, Config, Finding, Severity};
use crate::check::walk::page_of;
use crate::doc::canvas_pages;
use crate::js;
use crate::modes::{self, Collection};
use crate::resolve::SEP;

/// The document's 글자 배율 collection, when it has one.
pub fn scale_collection(doc: &Map<String, Value>) -> Option<Collection> {
    modes::collections(doc).into_iter().find(|c| !c.font_scale.is_empty() && c.extends.is_none())
}

fn factor(c: &Collection, mode: &str) -> f64 {
    c.font_scale.iter().find(|(m, _)| m == mode).map_or(1.0, |(_, f)| *f)
}

/// A text's size in `mode`, and whether it follows the collection (bound to one of its tokens).
fn size_in(node: &Map<String, Value>, tokens: &[&Map<String, Value>], c: &Collection, mode: &str) -> (f64, bool) {
    let raw = node.get("style").and_then(|s| s.get("fontSize"));
    if let Some(id) = crate::tokens::token_ref(raw) {
        if let Some(t) = tokens.iter().find(|t| t.get("id").is_some_and(|x| x == id)) {
            let follows = modes::collection_of(t) == c.id;
            let v = if follows { modes::value_in(t, mode) } else { t.get("value") };
            let n = js::finite(v).or_else(|| v.and_then(Value::as_str).map(js::number_from_str).filter(|n| n.is_finite())).unwrap_or(16.0);
            return (n, follows);
        }
    }
    (raw.and_then(Value::as_f64).or_else(|| raw.and_then(Value::as_str).and_then(|s| s.trim_end_matches("px").trim().parse().ok())).unwrap_or(16.0), false)
}

/// About how wide a line of copy is, in ems: Hangul and other wide letters one em, Latin about half.
fn ems(text: &str) -> f64 {
    text.chars()
        .map(|c| {
            if c.is_whitespace() {
                0.3
            } else if c.is_ascii() {
                0.56
            } else {
                1.0
            }
        })
        .sum()
}

/// The height the copy needs at `size` in a box `width` wide.
fn needed_height(node: &Map<String, Value>, text: &str, size: f64, width: f64) -> f64 {
    let lh = node.get("style").and_then(|s| s.get("lineHeight"));
    let line = match lh.and_then(Value::as_f64) {
        Some(v) if v > 4.0 => v,
        Some(v) => v * size,
        None => size * 1.4,
    };
    let per_line = (width / size).max(1.0);
    let lines: f64 = text.split('\n').map(|l| (ems(l) / per_line).ceil().max(1.0)).sum();
    lines * line
}

/// Findings for every text in the larger modes, and a summary for the report (`None` without a collection).
pub fn check(
    doc: &Value,
    expanded: &[Value],
    nodes: &[Value],
    raw: &HashMap<String, Loc>,
    config: &Config,
    page: Option<&str>,
) -> (Vec<Finding>, Option<Value>) {
    let empty = Map::new();
    let map = doc.as_object().unwrap_or(&empty);
    let Some(c) = scale_collection(map) else { return (vec![], None) };
    let applied = modes::applied(map);
    let tokens: Vec<&Map<String, Value>> = applied.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    let larger: Vec<String> = c.modes.iter().skip(1).cloned().collect();
    let pages = canvas_pages(doc);
    let mut out = Vec::new();
    let (mut texts, mut fixed) = (0usize, 0usize);
    let loc_of = |id: &str| {
        let base = id.split(SEP).next().unwrap_or(id);
        raw.get(id).or_else(|| raw.get(base)).cloned().unwrap_or_default()
    };
    fn walk<'a>(n: &'a Map<String, Value>, out: &mut Vec<&'a Map<String, Value>>) {
        if n.get("hidden").is_some_and(|h| h == true) {
            return;
        }
        if n.get("type").is_some_and(|t| t == "text") && n.get("text").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty()) {
            out.push(n);
        }
        for ch in n.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
            walk(ch, out);
        }
    }
    for (top, original) in expanded.iter().zip(nodes) {
        let on = page_of(&pages, original);
        let generated = original.get("generated").is_some() || original.get("component").is_some_and(|c| c == true);
        if generated || page.is_some_and(|p| p != on) || config.skips(&on) {
            continue;
        }
        let Some(top) = top.as_object() else { continue };
        let mut found = Vec::new();
        walk(top, &mut found);
        for n in found {
            texts += 1;
            let id = js::string(n.get("id"));
            let name = display_name(n, &id);
            let (base, follows) = size_in(n, &tokens, &c, c.base());
            if !follows {
                fixed += 1;
                let severity = config.severity("text-scale-fixed");
                if severity != Severity::Off {
                    let message = format!(
                        "'{name}'의 글자 크기({}px)가 {} 컬렉션 토큰이 아니라 큰 글씨 모드를 골라도 커지지 않아요. 글자 크기를 {} 토큰에 연결하세요.",
                        short(base),
                        c.name,
                        c.name
                    );
                    let mut f = Finding::new("text-scale-fixed", severity, id.clone(), &on, loc_of(&id).key("style").key("fontSize"), message);
                    f.extra.insert("fontSize".into(), json!(base));
                    out.push(f);
                }
            }
            let severity = config.severity("large-text-clip");
            let fixed_height = n.get("heightMode").is_none_or(|m| m == "fixed");
            let (w, h) = (js::finite(n.get("width")).unwrap_or(0.0), js::finite(n.get("height")).unwrap_or(0.0));
            if severity == Severity::Off || !fixed_height || w <= 0.0 || h <= 0.0 {
                continue;
            }
            let text = js::string(n.get("text"));
            // Copy that already does not fit is the 문구 tab's business, not a large-text problem.
            if needed_height(n, &text, base, w) > h + 1.0 {
                continue;
            }
            for m in &larger {
                let size = if follows { size_in(n, &tokens, &c, m).0 } else { base * factor(&c, m) / factor(&c, c.base()) };
                let need = needed_height(n, &text, size, w);
                if need > h + 1.0 {
                    let message = format!(
                        "'{name}'이 {} 모드(글자 {}px)에서 높이 약 {}px가 필요해 {}px 상자에서 잘릴 것 같아요(추정). 높이를 내용에 맞추거나(hug) 문구 점검으로 확인하세요.",
                        modes::mode_label(m),
                        short(size),
                        short(need.round()),
                        short(h)
                    );
                    let mut f = Finding::new("large-text-clip", severity, id.clone(), &on, loc_of(&id).key("heightMode"), message);
                    f.extra.insert("mode".into(), json!(m));
                    f.extra.insert("estimatedHeight".into(), json!(need.round()));
                    f.suggestion = Some("heightMode를 hug로".into());
                    out.push(f);
                    break;
                }
            }
        }
    }
    let info = json!({ "collection": c.id, "modes": c.modes, "scales": c.font_scale.iter().map(|(m, f)| (m.clone(), json!(f))).collect::<Map<String, Value>>(), "texts": texts, "notScaling": fixed });
    (out, Some(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{run_checks, Kind};

    #[test]
    fn large_mode_finds_fixed_and_clipped_text() {
        let doc = json!({ "version": 2,
            "tokenCollections": [{ "id": "text-scale", "name": "글자 배율", "modes": ["default", "large"], "fontScale": { "default": 1, "large": 1.3 } }],
            "tokens": [{ "id": "body", "name": "Body", "kind": "number", "collection": "text-scale", "value": 16, "values": { "large": 24 } }],
            "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 390, "height": 800, "children": [
                { "id": "fixed", "type": "text", "x": 0, "y": 0, "width": 300, "height": 40, "text": "안녕하세요", "style": { "fontSize": 14 } },
                { "id": "tight", "type": "text", "x": 0, "y": 40, "width": 140, "height": 24, "text": "오늘의 경기 일정", "style": { "fontSize": "var(--token-body)" } },
                { "id": "hug", "type": "text", "x": 0, "y": 80, "width": 120, "height": 24, "heightMode": "hug", "text": "오늘의 경기 일정", "style": { "fontSize": "var(--token-body)" } }
            ] }] });
        let report = run_checks(&doc, &[Kind::Accessibility], None, None, None);
        let found: Vec<(String, String)> = report["accessibility"]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["rule"].as_str().is_some_and(|r| r.starts_with("text-scale") || r.starts_with("large-text")))
            .map(|f| (f["rule"].as_str().unwrap().to_string(), f["nodeId"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(
            found,
            [("large-text-clip".to_string(), "tight".to_string()), ("text-scale-fixed".to_string(), "fixed".to_string())],
            "warnings before info"
        );
        assert_eq!(report["accessibility"]["fontScale"]["notScaling"], 1);
    }
}
