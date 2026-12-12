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

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub modes: Vec<String>,
    /// Mode → media query that turns it on in the exported site.
    pub media: Vec<(String, String)>,
    /// The collection this one extends (Figma's extended collections): it has the parent's modes
    /// and tokens, and only `overrides` some of their values.
    pub extends: Option<String>,
    /// Token id → mode → value, for an extension.
    pub overrides: Map<String, Value>,
    /// Mode → smallest viewport width (px) it applies from, for a `viewport-width` collection.
    pub viewport: Vec<(String, f64)>,
    /// Mode → how much larger text is in it (1, 1.3), for a 글자 배율 collection.
    pub font_scale: Vec<(String, f64)>,
}

impl Collection {
    pub fn base(&self) -> &str {
        self.modes.first().map(String::as_str).unwrap_or_default()
    }

    pub fn to_json(&self) -> Value {
        let media: Map<String, Value> = self.media.iter().map(|(m, q)| (m.clone(), json!(q))).collect();
        let mut v = json!({ "id": self.id, "name": self.name, "modes": self.modes, "media": media });
        if let Some(e) = &self.extends {
            v["extends"] = json!(e);
            v["overrides"] = Value::Object(self.overrides.clone());
        }
        if !self.viewport.is_empty() {
            v["viewport"] = Value::Object(self.viewport.iter().map(|(m, w)| (m.clone(), json!(w))).collect());
        }
        if !self.font_scale.is_empty() {
            v["fontScale"] = Value::Object(self.font_scale.iter().map(|(m, w)| (m.clone(), json!(w))).collect());
        }
        v
    }

    /// The mode a viewport of `width` px shows: the one with the largest start at or below it.
    pub fn mode_for_width(&self, width: f64) -> Option<&str> {
        let mut sorted: Vec<&(String, f64)> = self.viewport.iter().collect();
        sorted.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        sorted.iter().rev().find(|(_, w)| *w <= width).or(sorted.first()).map(|(m, _)| m.as_str())
    }
}

fn implicit_color() -> Collection {
    Collection {
        id: COLOR.into(),
        name: "색".into(),
        modes: vec!["light".into(), "dark".into()],
        media: vec![("dark".into(), KNOWN_MEDIA[0].1.into())],
        ..Default::default()
    }
}

/// Whether the document uses collections and modes beyond the light/dark theme.
pub fn uses_modes(doc: &Map<String, Value>) -> bool {
    doc.get(COLLECTIONS).and_then(Value::as_array).is_some_and(|c| !c.is_empty())
}

/// The document's collections: `color` first (implicit when not listed), then the listed ones.
pub fn collections(doc: &Map<String, Value>) -> Vec<Collection> {
    let numbers = |v: Option<&Value>| -> Vec<(String, f64)> {
        v.and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect()).unwrap_or_default()
    };
    let mut listed: Vec<Collection> = doc
        .get(COLLECTIONS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = c.get("id")?.as_str()?.to_string();
            let extends = c.get("extends").and_then(Value::as_str).map(str::to_string);
            let modes: Vec<String> = c.get("modes").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
            if modes.is_empty() && extends.is_none() {
                return None;
            }
            let media = c.get("media").and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect());
            Some(Collection {
                name: c.get("name").and_then(Value::as_str).unwrap_or(&id).to_string(),
                id,
                modes,
                media: media.unwrap_or_default(),
                overrides: c.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default(),
                extends,
                viewport: numbers(c.get("viewport")),
                font_scale: numbers(c.get("fontScale")),
            })
        })
        .collect();
    let mut out = Vec::new();
    if !listed.iter().any(|c| c.id == COLOR) {
        out.push(implicit_color());
    }
    // An extension has the modes (and media) of the collection at the root of its chain.
    for i in 0..listed.len() {
        if listed[i].extends.is_none() {
            continue;
        }
        let root = chain(&out.iter().chain(listed.iter()).cloned().collect::<Vec<_>>(), &listed[i].id).last().cloned();
        if let Some(root) = root.filter(|r| r.extends.is_none()) {
            listed[i].modes = root.modes.clone();
            listed[i].media = root.media.clone();
        } else {
            listed[i].modes.clear();
        }
    }
    out.extend(listed.into_iter().filter(|c| !c.modes.is_empty()));
    out
}

/// A collection and the collections it extends, nearest first (stops at a loop or a missing parent).
pub fn chain(all: &[Collection], id: &str) -> Vec<Collection> {
    let mut out: Vec<Collection> = Vec::new();
    let mut at = all.iter().find(|c| c.id == id);
    while let Some(c) = at {
        if out.iter().any(|x| x.id == c.id) {
            break;
        }
        out.push(c.clone());
        at = c.extends.as_deref().and_then(|p| all.iter().find(|x| x.id == p));
    }
    out
}

/// The collection an extension finally extends (itself when it extends nothing).
pub fn root_of(all: &[Collection], id: &str) -> String {
    chain(all, id).last().map(|c| c.id.clone()).unwrap_or_else(|| id.to_string())
}

/// Root key of the extension shown for a collection: `{ "<collection>": "<extension>" }`.
pub const EXTENDED: &str = "extended";

/// The extension shown for each collection that has one picked.
pub fn shown_extensions(doc: &Map<String, Value>) -> Vec<(String, String)> {
    let Some(picks) = doc.get(EXTENDED).and_then(Value::as_object) else { return vec![] };
    let all = collections(doc);
    picks
        .iter()
        .filter_map(|(k, v)| {
            let e = v.as_str()?;
            (all.iter().any(|c| c.id == e && c.extends.is_some()) && root_of(&all, e) == *k).then(|| (k.clone(), e.to_string()))
        })
        .collect()
}

/// Writes one mode's value into a token the way the format keeps it: the first mode in `value`,
/// the color collection's `dark` in `dark` (unless `values` has it), other modes in `values`.
pub fn put_mode_value(t: &mut Map<String, Value>, c: &Collection, mode: &str, v: &Value) {
    if mode == c.base() {
        if !v.is_null() {
            t.insert("value".into(), v.clone());
        }
        return;
    }
    let in_values = t.get("values").and_then(|x| x.get(mode)).is_some();
    if c.id == COLOR && mode == "dark" && !in_values {
        if v.is_null() {
            t.shift_remove("dark");
        } else {
            t.insert("dark".into(), v.clone());
        }
        return;
    }
    let mut values = t.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
    if v.is_null() {
        values.shift_remove(mode);
    } else {
        values.insert(mode.into(), v.clone());
    }
    if values.is_empty() {
        t.shift_remove("values");
    } else {
        t.insert("values".into(), Value::Object(values));
    }
}

/// The tokens with an extension's overrides written in (its whole chain, the root's parent values first).
pub fn tokens_with_extension(doc: &Map<String, Value>, extension: &str) -> Vec<Value> {
    let all = collections(doc);
    let mut tokens: Vec<Value> = doc.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut links = chain(&all, extension);
    let Some(root) = links.pop() else { return tokens };
    for ext in links.iter().rev() {
        for t in tokens.iter_mut().filter_map(Value::as_object_mut) {
            if collection_of(t) != root.id {
                continue;
            }
            let Some(by_mode) = t.get("id").and_then(Value::as_str).and_then(|id| ext.overrides.get(id)).and_then(Value::as_object).cloned() else { continue };
            for (mode, v) in by_mode.iter().filter(|(m, v)| root.modes.contains(m) && !v.is_null() && *v != "") {
                put_mode_value(t, &root, mode, v);
            }
        }
    }
    tokens
}

/// The document as it shows: the picked extensions' overrides written into its tokens. Borrowed
/// when nothing is extended, so documents without extensions read exactly as before.
pub fn applied(doc: &Map<String, Value>) -> std::borrow::Cow<'_, Map<String, Value>> {
    let shown = shown_extensions(doc);
    if shown.is_empty() {
        return std::borrow::Cow::Borrowed(doc);
    }
    let mut out = doc.clone();
    for (_, e) in shown {
        let tokens = tokens_with_extension(&out, &e);
        out.insert("tokens".into(), Value::Array(tokens));
    }
    std::borrow::Cow::Owned(out)
}

/// The document showing `extension` for its root collection instead of the picked one (`None`: the root itself).
pub fn with_extension(doc: &Map<String, Value>, root: &str, extension: Option<&str>) -> Map<String, Value> {
    let mut out = doc.clone();
    let mut picks = out.get(EXTENDED).and_then(Value::as_object).cloned().unwrap_or_default();
    match extension {
        Some(e) => picks.insert(root.into(), json!(e)),
        None => picks.shift_remove(root),
    };
    out.insert(EXTENDED.into(), Value::Object(picks));
    applied(&out).into_owned()
}

/// Widths (px) of every site page and its breakpoints, smallest first, without repeats.
pub fn breakpoint_widths(doc: &Map<String, Value>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for n in doc.get("nodes").and_then(Value::as_array).into_iter().flatten() {
        if n.get("type").is_none_or(|t| t != "frame") || n.get("component").is_some_and(|c| c == true) || n.get("generated").is_some() {
            continue;
        }
        let Some(bps) = n.get("breakpoints").and_then(Value::as_array).filter(|b| !b.is_empty()) else { continue };
        for w in bps.iter().filter_map(|b| b.get("width")).chain(n.get("width")).filter_map(Value::as_f64) {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Starts for the modes of a viewport-width collection from the document's breakpoints: the first
/// mode from 0, each next one from the next larger layout (SEED Design's `viewport-width` minWidth).
pub fn viewport_from_breakpoints(doc: &Map<String, Value>, modes: &[String]) -> Result<Map<String, Value>, String> {
    let widths = breakpoint_widths(doc);
    if widths.len() < modes.len() {
        return Err(format!(
            "모드 {}개에 맞출 브레이크포인트 너비가 {}개뿐입니다 ({}). 브레이크포인트를 더하거나 viewport에 너비를 직접 주세요",
            modes.len(),
            widths.len(),
            widths.iter().map(|w| js::num(*w)).collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(modes.iter().enumerate().map(|(i, m)| (m.clone(), json!(if i == 0 { 0.0 } else { widths[i] }))).collect())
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
                    let extends = c.get("extends");
                    if let Some(e) = extends {
                        extension_issues(doc, c, e, &at, check_value, &mut out);
                        continue;
                    }
                    for (key, what) in [("viewport", "최소 너비(px)"), ("fontScale", "글자 배율(1 = 원래 크기)")] {
                        let Some(v) = c.get(key) else { continue };
                        let ok = v.as_object().is_some_and(|m| {
                            m.iter().all(|(k, x)| {
                                x.as_f64().is_some_and(|n| n >= 0.0 && n.is_finite()) && modes.is_some_and(|ms| ms.iter().any(|y| y == k.as_str()))
                            })
                        });
                        if !ok {
                            out.errors.push(format!(
                                "{at}.{key}: 모드 이름 → {what} 숫자 객체여야 합니다 (예: {})",
                                if key == "viewport" { "{ \"base\": 0, \"md\": 768 }" } else { "{ \"default\": 1, \"large\": 1.3 }" }
                            ));
                        }
                    }
                    if c.get("viewport").is_some() && c.get("fontScale").is_some() {
                        out.errors.push(format!("{at}: viewport와 fontScale을 한 컬렉션에 함께 쓸 수 없습니다"));
                    }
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
    if let Some(picked) = doc.get(EXTENDED) {
        match picked.as_object() {
            None => out.errors.push(format!("{EXTENDED}: 컬렉션 id → 확장 컬렉션 id 객체여야 합니다 (예: {{ \"color\": \"brand-b\" }})")),
            Some(map) => {
                for (k, v) in map {
                    let ok = v.as_str().is_some_and(|e| all.iter().any(|c| c.id == e && c.extends.is_some()) && root_of(&all, e) == *k);
                    if !ok {
                        out.errors.push(format!("{EXTENDED}.{k}: {k}을 확장한 컬렉션 id여야 합니다"));
                    }
                }
            }
        }
    }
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
            if let Some(ext) = all.iter().find(|x| Some(x.id.as_str()) == c.as_str() && x.extends.is_some()) {
                out.errors.push(format!(
                    "{at}.collection: {}은 확장 컬렉션이라 토큰을 더할 수 없습니다. {}에 더하고 overrides로 값만 바꾸세요",
                    ext.id,
                    root_of(&all, &ext.id)
                ));
                continue;
            }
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

/// Problems with an extension: its parent, no loop, no modes of its own, and its overrides.
fn extension_issues(doc: &Map<String, Value>, c: &Value, extends: &Value, at: &str, check_value: &ValueCheck, out: &mut Issues) {
    let all = collections(doc);
    let id = c.get("id").and_then(Value::as_str).unwrap_or_default();
    let Some(parent) = extends.as_str().filter(|p| *p != id) else {
        out.errors.push(format!("{at}.extends: 확장할 다른 컬렉션의 id가 필요합니다 (예: \"color\")"));
        return;
    };
    let listed_ids: Vec<&str> = doc.get(COLLECTIONS).and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.get("id")?.as_str()).collect();
    if !listed_ids.contains(&parent) && parent != COLOR {
        out.errors.push(format!("{at}.extends: 없는 컬렉션 \"{parent}\"입니다"));
        return;
    }
    let Some(me) = all.iter().find(|x| x.id == id) else {
        out.errors.push(format!("{at}.extends: 확장이 돌고 돕니다 ({id} → {parent} → …). 맨 위는 확장이 아닌 컬렉션이어야 합니다"));
        return;
    };
    for key in ["modes", "media", "viewport", "fontScale"] {
        if c.get(key).is_some() {
            out.errors.push(format!("{at}.{key}: 확장 컬렉션은 {key}을 {}에서 물려받습니다. 빼세요", root_of(&all, id)));
        }
    }
    let root = root_of(&all, id);
    let Some(overrides) = c.get("overrides") else { return };
    let Some(map) = overrides.as_object() else {
        out.errors.push(format!("{at}.overrides: 토큰 id → {{ 모드: 값 }} 객체여야 합니다 (예: {{ \"brand\": {{ \"light\": \"#0a7\" }} }})"));
        return;
    };
    let tokens: Vec<&Map<String, Value>> = doc.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    for (tid, by_mode) in map {
        let Some(t) = tokens.iter().find(|t| t.get("id").is_some_and(|x| x == tid.as_str())) else {
            out.errors.push(format!("{at}.overrides.{tid}: 없는 토큰입니다"));
            continue;
        };
        if collection_of(t) != root {
            out.errors.push(format!("{at}.overrides.{tid}: {root} 컬렉션의 토큰만 덮어쓸 수 있습니다 (이 토큰은 {})", collection_of(t)));
            continue;
        }
        let Some(by_mode) = by_mode.as_object() else {
            out.errors.push(format!("{at}.overrides.{tid}: 모드 이름 → 값 객체여야 합니다"));
            continue;
        };
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or_default();
        for (mode, v) in by_mode {
            if !me.modes.contains(mode) {
                out.errors.push(format!("{at}.overrides.{tid}.{mode}: {root}에 없는 모드입니다 ({})", me.modes.join(", ")));
            } else {
                check_value(kind, Some(v), &format!("{at}.overrides.{tid}.{mode}"), out);
            }
        }
    }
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
