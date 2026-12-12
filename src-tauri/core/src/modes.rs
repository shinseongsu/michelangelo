//! Token collections and modes: each token belongs to one collection, and each collection has
//! modes (color: light and dark; text size: default and large; motion: default and reduced; a
//! brand: a and b). A token keeps its first mode's value in `value`, its `dark` value in `dark` (as
//! before modes), and any other mode's value in `values: { <mode>: … }`.
//!
//! A document without `tokenCollections` has one collection, `color`, with the modes light and
//! dark, and every token is in it; `theme` picks its mode. That is the format from before modes,
//! read and written unchanged. `tokenCollections` lists collections (and may redefine `color`);
//! `modes` picks the shown mode of every collection but `color`, which keeps using `theme`. Like
//! DTCG 2025.10, the modes of a token are values of one token rather than separate tokens.
//!
//! In the exported site the shown modes are the CSS variables on `:root`; when the document lists
//! collections, every mode can also be chosen with `data-mode-<collection>="<mode>"` on the page
//! root, and a mode with a `media` query (`(prefers-color-scheme: dark)`,
//! `(prefers-reduced-motion: reduce)`) applies by itself when the query matches.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::js;
use crate::Issues;

/// The collection every token without `collection` belongs to; its mode is `theme`.
pub const COLOR: &str = "color";
/// Root key of the collection list. (`collections` is taken by data tables.)
pub const COLLECTIONS: &str = "tokenCollections";
/// Root key of the chosen modes, by collection id (all but `color`).
pub const MODES: &str = "modes";

/// Suggested media queries for well-known mode names, used when a collection is made in the editor.
pub const KNOWN_MEDIA: [(&str, &str); 3] =
    [("dark", "(prefers-color-scheme: dark)"), ("reduced", "(prefers-reduced-motion: reduce)"), ("more", "(prefers-contrast: more)")];

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub modes: Vec<String>,
    /// Mode → media query that turns it on in the exported site.
    pub media: Vec<(String, String)>,
}

impl Collection {
    pub fn base(&self) -> &str {
        self.modes.first().map(String::as_str).unwrap_or_default()
    }

    pub fn to_json(&self) -> Value {
        let media: Map<String, Value> = self.media.iter().map(|(m, q)| (m.clone(), json!(q))).collect();
        json!({ "id": self.id, "name": self.name, "modes": self.modes, "media": media })
    }
}

fn implicit_color() -> Collection {
    Collection { id: COLOR.into(), name: "색".into(), modes: vec!["light".into(), "dark".into()], media: vec![("dark".into(), KNOWN_MEDIA[0].1.into())] }
}

/// Whether the document uses collections and modes beyond the light/dark theme.
pub fn uses_modes(doc: &Map<String, Value>) -> bool {
    doc.get(COLLECTIONS).and_then(Value::as_array).is_some_and(|c| !c.is_empty())
}

/// The document's collections: `color` first (implicit when not listed), then the listed ones.
pub fn collections(doc: &Map<String, Value>) -> Vec<Collection> {
    let listed: Vec<Collection> = doc
        .get(COLLECTIONS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = c.get("id")?.as_str()?.to_string();
            let modes: Vec<String> = c.get("modes")?.as_array()?.iter().filter_map(|m| m.as_str().map(str::to_string)).collect();
            if modes.is_empty() {
                return None;
            }
            let media = c.get("media").and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect());
            Some(Collection { name: c.get("name").and_then(Value::as_str).unwrap_or(&id).to_string(), id, modes, media: media.unwrap_or_default() })
        })
        .collect();
    let mut out = Vec::new();
    if !listed.iter().any(|c| c.id == COLOR) {
        out.push(implicit_color());
    }
    out.extend(listed);
    out
}

/// The collection a token belongs to.
pub fn collection_of(token: &Map<String, Value>) -> &str {
    token.get("collection").and_then(Value::as_str).filter(|c| !c.is_empty()).unwrap_or(COLOR)
}

/// The shown mode of each collection: `theme` for `color`, `modes[<id>]` for the others, else the first mode.
pub fn selected(doc: &Map<String, Value>) -> HashMap<String, String> {
    let picked = doc.get(MODES).and_then(Value::as_object);
    collections(doc)
        .into_iter()
        .map(|c| {
            let want = if c.id == COLOR { doc.get("theme") } else { picked.and_then(|p| p.get(&c.id)) };
            let mode = want.and_then(Value::as_str).filter(|m| c.modes.iter().any(|x| x == m)).map(str::to_string);
            // An old document may say theme "dark" while light is the only mode it lists.
            let mode = mode.or_else(|| (c.id == COLOR).then(|| want.and_then(Value::as_str).filter(|m| *m == "dark").map(str::to_string)).flatten());
            (c.id.clone(), mode.unwrap_or_else(|| c.base().to_string()))
        })
        .collect()
}

fn set(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| *v != "")
}

/// A token's value in `mode`: `values[mode]`, else `dark` for the mode named dark, else `value`.
pub fn value_in<'a>(token: &'a Map<String, Value>, mode: &str) -> Option<&'a Value> {
    set(token.get("values").and_then(|v| v.get(mode))).or_else(|| if mode == "dark" { set(token.get("dark")) } else { None }).or(token.get("value"))
}

/// A token's value in the modes `chosen` picks (by collection id).
pub fn value_with<'a>(token: &'a Map<String, Value>, chosen: &HashMap<String, String>) -> Option<&'a Value> {
    match chosen.get(collection_of(token)) {
        Some(mode) => value_in(token, mode),
        None => token.get("value"),
    }
}

/// Whether a token has its own value for `mode` (not falling back to `value`).
pub fn has_value(token: &Map<String, Value>, mode: &str) -> bool {
    set(token.get("values").and_then(|v| v.get(mode))).is_some() || (mode == "dark" && set(token.get("dark")).is_some())
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A `theme` that is not a mode of the color collection (light or dark before modes).
pub fn theme_error(doc: &Map<String, Value>) -> Option<String> {
    let theme = doc.get("theme")?;
    let all = collections(doc);
    let color = all.iter().find(|c| c.id == COLOR);
    let ok = theme.as_str().is_some_and(|t| t == "light" || t == "dark" || color.is_some_and(|c| c.modes.iter().any(|m| m == t)));
    match ok {
        true => None,
        false if uses_modes(doc) => Some("theme: color 컬렉션의 모드 중 하나가 필요합니다".into()),
        false => Some("theme: light 또는 dark가 필요합니다".into()),
    }
}

/// Checks one token value of a kind (`color`, `number`, `string`) at a JSON path.
pub type ValueCheck = dyn Fn(&str, Option<&Value>, &str, &mut Issues);

/// Problems with `tokenCollections`, `modes`, and the collection of each token. `check_value`
/// checks one token value of a kind at a JSON path.
pub fn mode_issues(doc: &Map<String, Value>, check_value: &ValueCheck) -> Issues {
    let mut out = Issues::default();
    if let Some(list) = doc.get(COLLECTIONS) {
        match list.as_array() {
            None => out
                .errors
                .push(format!("{COLLECTIONS}: 배열이어야 합니다 (예: [{{ \"id\": \"motion\", \"name\": \"모션\", \"modes\": [\"default\", \"reduced\"] }}])")),
            Some(list) => {
                let mut seen = std::collections::HashSet::new();
                for (i, c) in list.iter().enumerate() {
                    let at = format!("{COLLECTIONS}[{i}]");
                    match c.get("id").and_then(Value::as_str) {
                        Some(id) if is_id(id) => {
                            if !seen.insert(id) {
                                out.errors.push(format!("{at}.id: id 중복 \"{id}\""));
                            }
                        }
                        _ => out.errors.push(format!("{at}.id: 영문·숫자·_·-로만 된 문자열이어야 합니다 (예: \"motion\")")),
                    }
                    let modes = c.get("modes").and_then(Value::as_array);
                    match modes {
                        Some(m) if !m.is_empty() && m.iter().all(|x| x.as_str().is_some_and(is_id)) => {
                            let mut names = std::collections::HashSet::new();
                            for x in m.iter().filter_map(Value::as_str) {
                                if !names.insert(x) {
                                    out.errors.push(format!("{at}.modes: 모드 중복 \"{x}\""));
                                }
                            }
                        }
                        _ => out.errors.push(format!("{at}.modes: 모드 이름(영문·숫자·_·-) 배열이 필요합니다 (예: [\"light\", \"dark\"])")),
                    }
                    if let Some(media) = c.get("media") {
                        let ok = media
                            .as_object()
                            .is_some_and(|m| m.iter().all(|(k, v)| v.is_string() && modes.is_some_and(|ms| ms.iter().any(|x| x == k.as_str()))));
                        if !ok {
                            out.errors.push(format!(
                                "{at}.media: 모드 이름 → 미디어 쿼리 문자열 객체여야 합니다 (예: {{ \"dark\": \"(prefers-color-scheme: dark)\" }})"
                            ));
                        }
                    }
                }
            }
        }
    }
    let all = collections(doc);
    if let Some(picked) = doc.get(MODES) {
        match picked.as_object() {
            None => out.errors.push(format!("{MODES}: 컬렉션 id → 모드 이름 객체여야 합니다 (예: {{ \"motion\": \"reduced\" }})")),
            Some(map) => {
                for (k, v) in map {
                    match all.iter().find(|c| c.id == *k) {
                        _ if k == COLOR => out.warnings.push(format!("{MODES}.{k}: color 컬렉션의 모드는 theme으로 고릅니다")),
                        None => out.errors.push(format!("{MODES}.{k}: 없는 컬렉션입니다. {COLLECTIONS}에 추가하세요")),
                        Some(c) if !v.as_str().is_some_and(|m| c.modes.iter().any(|x| x == m)) => {
                            out.errors.push(format!("{MODES}.{k}: {} 중 하나여야 합니다", c.modes.join(", ")))
                        }
                        Some(_) => {}
                    }
                }
            }
        }
    }
    for (i, t) in doc.get("tokens").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let Some(t) = t.as_object() else { continue };
        let at = format!("tokens[{i}]");
        if let Some(c) = t.get("collection") {
            if !c.as_str().is_some_and(|c| all.iter().any(|x| x.id == c)) {
                out.errors.push(format!("{at}.collection: 없는 컬렉션 {}. {COLLECTIONS}에 추가하세요", js::stringify(c, 0)));
                continue;
            }
        }
        let Some(values) = t.get("values") else { continue };
        let Some(values) = values.as_object() else {
            out.errors.push(format!("{at}.values: 모드 이름 → 값 객체여야 합니다 (예: {{ \"large\": 20 }})"));
            continue;
        };
        let collection = all.iter().find(|c| c.id == collection_of(t));
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or_default();
        for (mode, v) in values {
            if !collection.is_some_and(|c| c.modes.iter().any(|m| m == mode)) {
                out.errors.push(format!("{at}.values.{mode}: 컬렉션 {}에 없는 모드입니다", collection_of(t)));
            } else if v != "" {
                check_value(kind, Some(v), &format!("{at}.values.{mode}"), &mut out);
            }
        }
    }
    out
}

/// One set of chosen modes for every combination of the modes of `ids` (the other collections keep
/// their shown mode), at most `limit` of them. Each comes with a short name such as `dark · b`.
pub fn combinations(doc: &Map<String, Value>, ids: &[String], limit: usize) -> Vec<(String, HashMap<String, String>)> {
    let shown = selected(doc);
    let all = collections(doc);
    let mut out: Vec<(Vec<String>, HashMap<String, String>)> = vec![(vec![], shown)];
    for c in all.iter().filter(|c| ids.contains(&c.id)) {
        let mut next = Vec::new();
        for (names, chosen) in &out {
            for m in &c.modes {
                let mut chosen = chosen.clone();
                chosen.insert(c.id.clone(), m.clone());
                let mut names = names.clone();
                names.push(m.clone());
                next.push((names, chosen));
            }
        }
        out = next;
        out.truncate(limit);
    }
    out.into_iter().map(|(names, chosen)| (names.join(" · "), chosen)).collect()
}

/// Shows a mode name in Korean where it is a known one.
pub fn mode_label(mode: &str) -> String {
    match mode {
        "light" => "라이트".into(),
        "dark" => "다크".into(),
        "default" => "기본".into(),
        "large" => "큰 글씨".into(),
        "reduced" => "줄임".into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn old_documents_have_one_color_collection() {
        let doc = map(json!({ "theme": "dark", "tokens": [{ "id": "a", "kind": "color", "value": "#fff", "dark": "#000" }] }));
        assert!(!uses_modes(&doc));
        let c = collections(&doc);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].modes, ["light", "dark"]);
        assert_eq!(selected(&doc)["color"], "dark");
        let t = map(doc["tokens"][0].clone());
        assert_eq!(value_with(&t, &selected(&doc)), Some(&json!("#000")));
        assert_eq!(value_in(&t, "light"), Some(&json!("#fff")));
    }

    #[test]
    fn modes_pick_values_per_collection() {
        let doc = map(json!({
            "tokenCollections": [{ "id": "text", "name": "글자 배율", "modes": ["default", "large"] }],
            "modes": { "text": "large" },
            "tokens": [{ "id": "body", "kind": "number", "collection": "text", "value": 16, "values": { "large": 20 } }]
        }));
        let t = map(doc["tokens"][0].clone());
        assert_eq!(value_with(&t, &selected(&doc)), Some(&json!(20)));
        assert_eq!(
            combinations(&doc, &["color".into(), "text".into()], 10).iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
            ["light · default", "light · large", "dark · default", "dark · large"]
        );
    }

    #[test]
    fn reports_unknown_collections_and_modes() {
        let doc = map(json!({
            "tokenCollections": [{ "id": "m", "modes": ["a", "a"] }],
            "modes": { "x": "y", "m": "b" },
            "tokens": [{ "id": "t", "kind": "number", "collection": "m", "value": 1, "values": { "z": 2 } }]
        }));
        let issues = mode_issues(&doc, &|_, _, _, _| {});
        assert_eq!(issues.errors.len(), 4, "{:?}", issues.errors);
    }
}
