//! Design values (tokens) and the modes they show (see [`crate::modes`]). A token becomes the CSS variable `--token-<id>`,
//! and a style value binds to it with `"var(--token-<id>)"`. `number` tokens are px and are stored as
//! JSON numbers; a number written as a string ("4", as older files did) still works with a warning.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::js;
use crate::modes;
use crate::Issues;

pub const TOKEN_KINDS: [&str; 3] = ["color", "number", "string"];

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn is_token_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_token_char)
}

/// A number written as a string, such as "4" or "-1.5".
fn numeric_string(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !js::trim(s).is_empty() && js::number_from_str(s).is_finite())
}

/// Checks one `value` or `dark` of a token; `at` is its JSON path.
fn check_value(kind: &str, value: Option<&Value>, at: &str, out: &mut Issues) {
    if kind == "number" {
        if js::finite(value).is_some() {
            return;
        }
        match value.and_then(numeric_string) {
            Some(s) => out
                .warnings
                .push(format!("{at}: 숫자를 문자열 \"{s}\"로 썼습니다. 따옴표 없이 {}로 쓰세요 (number 토큰은 px)", js::num(js::number_from_str(s)))),
            None => out.errors.push(format!("{at}: number 토큰의 값은 숫자여야 합니다. 단위 없이 숫자만 쓰세요 (예: 16 → 16px)")),
        }
    } else if !value.is_some_and(Value::is_string) {
        let example = if kind == "color" { "\"#6366f1\"" } else { "\"Pretendard\"" };
        out.errors.push(format!("{at}: {kind} 토큰의 값은 문자열이어야 합니다 (예: {example})"));
    }
}

/// Problems with `tokens` and `theme`. Errors make the file invalid; warnings do not.
pub fn token_issues(doc: &Map<String, Value>) -> Issues {
    let mut out = Issues::default();
    out.errors.extend(modes::theme_error(doc));
    let more = modes::mode_issues(doc, &check_value);
    let Some(tokens) = doc.get("tokens") else {
        out.errors.extend(more.errors);
        out.warnings.extend(more.warnings);
        return out;
    };
    let Some(tokens) = tokens.as_array() else {
        out.errors.push("tokens: 배열이어야 합니다 (예: [{ \"id\": \"brand\", \"name\": \"Brand\", \"kind\": \"color\", \"value\": \"#6366f1\" }])".into());
        return out;
    };
    let mut seen = std::collections::HashSet::new();
    for (i, t) in tokens.iter().enumerate() {
        let at = format!("tokens[{i}]");
        let Some(t) = t.as_object() else {
            out.errors.push(format!("{at}: id, name, kind, value가 있는 객체여야 합니다"));
            continue;
        };
        match t.get("id").and_then(Value::as_str) {
            Some(id) if is_token_id(id) => {
                if !seen.insert(id) {
                    out.errors.push(format!("{at}.id: id 중복 \"{id}\". 다른 id로 바꾸세요"));
                }
            }
            _ => out.errors.push(format!("{at}.id: 영문·숫자·_·-로만 된 문자열이어야 합니다 (예: \"space-small\")")),
        }
        if !t.get("name").is_some_and(Value::is_string) {
            out.errors.push(format!("{at}.name: 문자열이 필요합니다"));
        }
        let Some(kind) = t.get("kind").and_then(Value::as_str).filter(|k| TOKEN_KINDS.contains(k)) else {
            out.errors.push(format!("{at}.kind: {} 중 하나여야 합니다", TOKEN_KINDS.join(", ")));
            continue;
        };
        if let Some(u) = t.get("unit") {
            if kind != "number" || !u.as_str().is_some_and(|u| u.is_empty() || u == "px") {
                out.errors.push(format!("{at}.unit: number 토큰에만 \"px\"(기본) 또는 \"\"(단위 없음, 예: 줄 간격 1.5)로 씁니다"));
            }
        }
        check_value(kind, t.get("value"), &format!("{at}.value"), &mut out);
        if t.contains_key("dark") {
            check_value(kind, t.get("dark"), &format!("{at}.dark"), &mut out);
        }
    }
    out.errors.extend(more.errors);
    out.warnings.extend(more.warnings);
    out
}

/// Every `var(--token-<id>)` in a string, in order.
fn token_refs(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("var(--token-") {
        let after = &rest[i + "var(--token-".len()..];
        let len = after.find(|c: char| !is_token_char(c)).unwrap_or(after.len());
        if len > 0 && after[len..].starts_with(')') {
            out.push(&after[..len]);
            rest = &after[len + 1..];
        } else {
            rest = &rest[i + 1..];
        }
    }
    out
}

/// Style values that name a token the document does not have. Only a warning: the browser ignores the value.
pub fn missing_token_refs(doc: &Map<String, Value>) -> Vec<String> {
    let ids: Vec<&str> =
        doc.get("tokens").and_then(Value::as_array).map(|t| t.iter().filter_map(|t| t.get("id").and_then(Value::as_str)).collect()).unwrap_or_default();
    let mut out = Vec::new();
    fn walk(value: &Value, at: &str, ids: &[&str], out: &mut Vec<String>) {
        match value {
            Value::String(s) => {
                if s.starts_with("data:") {
                    return;
                }
                for id in token_refs(s) {
                    if !ids.contains(&id) {
                        out.push(format!("{at}: 없는 디자인 값 \"{id}\"을 씁니다. tokens에 추가하거나 값을 바꾸세요"));
                    }
                }
            }
            Value::Array(items) => items.iter().enumerate().for_each(|(i, v)| walk(v, &format!("{at}[{i}]"), ids, out)),
            Value::Object(map) => js::entries(map).into_iter().for_each(|(k, v)| walk(v, &format!("{at}.{k}"), ids, out)),
            _ => {}
        }
    }
    if let Some(nodes) = doc.get("nodes").and_then(Value::as_array) {
        for (i, n) in nodes.iter().enumerate() {
            walk(n, &format!("nodes[{i}]"), &ids, &mut out);
        }
    }
    out
}

/// The token id when a style value is exactly one token binding, such as "var(--token-brand)".
pub fn token_ref(value: Option<&Value>) -> Option<&str> {
    let s = js::trim(value?.as_str()?);
    let id = s.strip_prefix("var(--token-")?.strip_suffix(')')?;
    is_token_id(id).then_some(id)
}

/// `--token-<id>:<value>` declarations for the tokens `keep` accepts, each in the mode `chosen`
/// picks for its collection, joined with `;`; number tokens are px.
pub fn declarations_with(doc: &Map<String, Value>, chosen: &HashMap<String, String>, keep: &dyn Fn(&Map<String, Value>) -> bool) -> String {
    let Some(tokens) = doc.get("tokens").and_then(Value::as_array) else { return String::new() };
    let mut vars: Map<String, Value> = Map::new();
    for t in tokens.iter().filter_map(Value::as_object).filter(|t| keep(t)) {
        let id: String = js::string(t.get("id")).chars().map(|c| if is_token_char(c) { c } else { '-' }).collect();
        let unit = unit_of(t);
        let value: String = format!("{}{unit}", js::string(modes::value_with(t, chosen))).chars().filter(|c| !";{}<>".contains(*c)).collect();
        vars.insert(format!("--token-{id}"), Value::String(value));
    }
    js::entries(&vars).into_iter().map(|(k, v)| format!("{k}:{}", v.as_str().unwrap_or_default())).collect::<Vec<_>>().join(";")
}

/// The CSS unit of a token's values: `px` for a number token, none for a unitless one (`"unit": ""`,
/// such as a line height or weight imported from DTCG `number`) and for other kinds.
pub fn unit_of(t: &Map<String, Value>) -> &'static str {
    match (t.get("kind").and_then(Value::as_str), t.get("unit").and_then(Value::as_str)) {
        (Some("number"), Some("")) => "",
        (Some("number"), _) => "px",
        _ => "",
    }
}

/// `--token-<id>:<value>` declarations for the document's shown modes (and extensions), joined with `;`.
pub fn variable_css(doc: &Map<String, Value>) -> String {
    let doc = modes::applied(doc);
    declarations_with(&doc, &modes::selected(&doc), &|_| true)
}

/// The CSS for tokens in the exported site: the shown modes on `:root`, and when the document lists
/// collections, every other mode under `data-mode-<collection>` and its media query.
pub fn site_css(doc: &Map<String, Value>, force: bool) -> String {
    if !doc.get("tokens").and_then(Value::as_array).is_some_and(|t| !t.is_empty()) {
        return String::new();
    }
    if !modes::uses_modes(doc) {
        return format!(":root{{{}}}", variable_css(doc));
    }
    let original = doc;
    let applied = modes::applied(doc);
    let doc = &*applied;
    let all = modes::collections(doc);
    // A viewport-width collection starts from its narrowest mode and grows with the window.
    let mut shown = modes::selected(doc);
    for c in all.iter().filter(|c| !c.viewport.is_empty()) {
        if let Some(m) = c.mode_for_width(0.0) {
            shown.insert(c.id.clone(), m.to_string());
        }
    }
    let mut out = format!(":root{{{}}}", declarations_with(doc, &shown, &|_| true));
    for c in &all {
        out.push_str(&mode_rules(doc, c, &shown, "", force));
    }
    // Every extension (and the collection itself) can be picked with data-extend-<collection>.
    let mut roots: Vec<String> = Vec::new();
    for c in all.iter().filter(|c| c.extends.is_some()) {
        let root = modes::root_of(&all, &c.id);
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    for root in roots {
        let Some(rc) = all.iter().find(|c| c.id == root) else { continue };
        let options =
            std::iter::once(None).chain(all.iter().filter(|c| c.extends.is_some() && modes::root_of(&all, &c.id) == root).map(|c| Some(c.id.as_str())));
        for ext in options {
            let with = modes::with_extension(original, &root, ext);
            let attr = format!("[data-extend-{root}=\"{}\"]", ext.unwrap_or(&root));
            let decls = declarations_with(&with, &shown, &|t| modes::collection_of(t) == root);
            if decls.is_empty() {
                continue;
            }
            out.push_str(&format!(":root{attr}{{{decls}}}"));
            out.push_str(&mode_rules(&with, rc, &shown, &attr, force));
        }
    }
    out
}

/// The rules of one collection's modes: `data-mode-<collection>` for each, and the media queries
/// that turn a mode on by themselves (`media`, or the widths of a viewport-width collection).
/// `scope` narrows every rule (an extension's `[data-extend-…]`).
fn mode_rules(doc: &Map<String, Value>, c: &modes::Collection, shown: &HashMap<String, String>, scope: &str, force: bool) -> String {
    let mut out = String::new();
    let attr = format!("data-mode-{}", c.id);
    let picked = shown.get(&c.id).cloned().unwrap_or_default();
    let clean = |q: &str| -> String { q.chars().filter(|c| !"{}<>;".contains(*c)).collect() };
    let media_of = |mode: &str| c.media.iter().find(|(x, _)| x == mode).map(|(_, q)| q.as_str());
    let mut widths: Vec<(f64, String)> = Vec::new();
    for m in &c.modes {
        let mut chosen = shown.clone();
        chosen.insert(c.id.clone(), m.clone());
        let decls = declarations_with(doc, &chosen, &|t| modes::collection_of(t) == c.id);
        if decls.is_empty() {
            continue;
        }
        out.push_str(&format!(":root{scope}[{attr}=\"{m}\"]{{{decls}}}"));
        if let Some((_, w)) = c.viewport.iter().find(|(x, _)| x == m) {
            if *m != picked {
                widths.push((*w, decls));
            }
            continue;
        }
        if force || *m == picked {
            continue;
        }
        if let Some(q) = media_of(m) {
            out.push_str(&format!("@media {}{{:root{scope}:not([{attr}]){{{decls}}}}}", clean(q)));
        } else if let (true, Some(q)) = (m == c.base(), media_of(&picked)) {
            // The document shows a mode with a query (dark); people whose device does not match get the first mode.
            out.push_str(&format!("@media not all and {}{{:root{scope}:not([{attr}]){{{decls}}}}}", clean(q)));
        }
    }
    widths.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (w, decls) in widths {
        out.push_str(&format!("@media (min-width:{}px){{:root{scope}:not([{attr}]){{{decls}}}}}", js::num(w)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_token_references() {
        assert_eq!(token_refs("var(--token-a) var(--token-b-2)x var(--token-)"), ["a", "b-2"]);
        assert_eq!(token_ref(Some(&json!(" var(--token-space) "))), Some("space"));
        assert_eq!(token_ref(Some(&json!("var(--token-a) var(--token-b)"))), None);
    }

    #[test]
    fn variables_follow_the_theme() {
        let doc = json!({ "theme": "dark", "tokens": [
            { "id": "brand", "kind": "color", "value": "#111", "dark": "#eee" },
            { "id": "space", "kind": "number", "value": 4 },
            { "id": "font", "kind": "string", "value": "A;{B}", "dark": "" }
        ] });
        assert_eq!(variable_css(doc.as_object().unwrap()), "--token-brand:#eee;--token-space:4px;--token-font:AB");
    }
}
