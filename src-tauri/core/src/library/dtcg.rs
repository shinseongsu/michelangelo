//! Design values as a W3C Design Tokens Community Group file (DTCG format 2025.10), out and in.
//!
//! Out: one group per collection, each token with `$type` and its first mode's `$value` in the
//! standard shape (color as `{ colorSpace: "srgb", components, alpha?, hex }`, a px number as
//! dimension `{ value, unit: "px" }`, a unitless number as `number`, a token binding as the alias
//! `"{collection.id}"`), so Style Dictionary 5, Terrazzo, Figma, and Tokens Studio can read it. What
//! the standard has no place for goes under `$extensions["app.michelangelo"]`: the other modes'
//! values (`modes`), the token's name, the exact CSS text of a color, and on the root the collections,
//! the picked modes, and the theme. An extended collection is a group with `$extends`, holding only
//! the tokens it overrides. Strings are `$type: "string"`, as Figma's export writes them.
//!
//! In: a file this module wrote comes back exactly (the same tokens, collections, and picks). A file
//! from another tool is read group by group: `$type` is inherited from the closest group, aliases
//! become `var(--token-…)`, a token's id is its path joined with `-`, and composite types (shadow,
//! typography, border, gradient, transition, strokeStyle) are skipped with a reason. `$description`
//! and other tools' `$extensions` are kept on the token (`description`, `extensions`) and written
//! out again.

use serde_json::{json, Map, Value};

use crate::check::color;
use crate::js;
use crate::modes::{self, Collection, COLLECTIONS, COLOR, EXTENDED, MODES};

/// The `$extensions` key of this app.
pub const EXT: &str = "app.michelangelo";
/// Where the editor and `export_tokens` write the file by default.
pub const DEFAULT_FILE: &str = "design/tokens.tokens.json";

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// A color in the DTCG 2025.10 shape, or `None` when the text is not one plain color.
fn color_value(css: &str) -> Option<Value> {
    let c = color::parse(css)?;
    let opaque = color::Rgba { a: 1.0, ..c };
    let mut v = json!({ "colorSpace": "srgb", "components": [round4(c.r / 255.0), round4(c.g / 255.0), round4(c.b / 255.0)] });
    if c.a < 1.0 {
        v["alpha"] = json!(round4(c.a));
    }
    v["hex"] = json!(opaque.hex());
    Some(v)
}

/// The CSS text of a DTCG color (`hex` when it matches the components, else `rgb()`/`rgba()`).
fn css_color(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return color::parse(s).map(|_| s.to_string());
    }
    let comps: Vec<f64> = v.get("components")?.as_array()?.iter().filter_map(Value::as_f64).collect();
    if comps.len() != 3 || v.get("colorSpace").and_then(Value::as_str).is_some_and(|s| s != "srgb") {
        return None;
    }
    let alpha = v.get("alpha").and_then(Value::as_f64).unwrap_or(1.0);
    let c = color::Rgba { r: comps[0] * 255.0, g: comps[1] * 255.0, b: comps[2] * 255.0, a: alpha };
    if alpha >= 1.0 {
        return Some(c.hex());
    }
    let ch = |x: f64| x.round().clamp(0.0, 255.0);
    Some(format!("rgba({}, {}, {}, {})", ch(c.r), ch(c.g), ch(c.b), js::num(round4(alpha))))
}

struct Tok<'a> {
    t: &'a Map<String, Value>,
    id: String,
    coll: String,
}

/// The DTCG `$type` of a token.
fn dtcg_type(t: &Map<String, Value>) -> &'static str {
    match t.get("kind").and_then(Value::as_str) {
        Some("color") => "color",
        Some("number") if crate::tokens::unit_of(t).is_empty() => "number",
        Some("number") => "dimension",
        _ => "string",
    }
}

/// One value of a token in DTCG form; `extra` gets what the standard cannot hold (the exact CSS text).
fn out_value(v: &Value, t: &Map<String, Value>, all: &[Tok], extra: &mut Map<String, Value>) -> Value {
    if let Some(id) = crate::tokens::token_ref(Some(v)) {
        if let Some(target) = all.iter().find(|x| x.id == id) {
            return json!(format!("{{{}.{}}}", target.coll, target.id));
        }
    }
    match dtcg_type(t) {
        "color" => match v.as_str().and_then(color_value) {
            Some(c) => {
                if c["hex"] != *v || c.get("alpha").is_some() {
                    extra.insert("css".into(), v.clone());
                }
                c
            }
            None => {
                extra.insert("css".into(), v.clone());
                v.clone()
            }
        },
        "dimension" => match js::finite(Some(v)).or_else(|| v.as_str().map(js::number_from_str).filter(|n| n.is_finite())) {
            Some(n) => {
                if !v.is_number() {
                    extra.insert("raw".into(), v.clone());
                }
                json!({ "value": if v.is_number() { v.clone() } else { json!(n) }, "unit": "px" })
            }
            None => v.clone(),
        },
        _ => v.clone(),
    }
}

/// The token's own values in modes other than the first, by mode.
fn own_modes(t: &Map<String, Value>, c: &Collection) -> Vec<(String, Value)> {
    c.modes.iter().skip(1).filter(|m| modes::has_value(t, m)).filter_map(|m| Some((m.clone(), modes::value_in(t, m)?.clone()))).collect()
}

fn token_out(tok: &Tok, c: &Collection, all: &[Tok]) -> Value {
    let t = tok.t;
    let mut ext = Map::new();
    let mut out = Map::new();
    out.insert("$type".into(), json!(dtcg_type(t)));
    let mut extra = Map::new();
    out.insert("$value".into(), out_value(t.get("value").unwrap_or(&Value::Null), t, all, &mut extra));
    if let Some(d) = t.get("description").and_then(Value::as_str) {
        out.insert("$description".into(), json!(d));
    }
    if t.get("name").and_then(Value::as_str) != Some(tok.id.as_str()) {
        ext.insert("name".into(), t.get("name").cloned().unwrap_or(Value::Null));
    }
    if t.get("kind").and_then(Value::as_str) == Some("string") {
        ext.insert("kind".into(), json!("string"));
    }
    ext.extend(extra);
    // `dark` and `values` both hold the dark mode in older files; say which one this token used.
    if t.get("values").and_then(|v| v.get("dark")).is_some() && c.id == COLOR {
        ext.insert("darkInValues".into(), json!(true));
    }
    let mut by_mode = Map::new();
    for (m, v) in own_modes(t, c) {
        let mut extra = Map::new();
        let dv = out_value(&v, t, all, &mut extra);
        by_mode.insert(m.clone(), if extra.is_empty() { dv } else { json!({ "$value": dv, "css": extra.get("css").or(extra.get("raw")) }) });
    }
    if !by_mode.is_empty() {
        ext.insert("modes".into(), Value::Object(by_mode));
    }
    let mut exts = t.get("extensions").and_then(Value::as_object).cloned().unwrap_or_default();
    if !ext.is_empty() {
        exts.insert(EXT.into(), Value::Object(ext));
    }
    if !exts.is_empty() {
        out.insert("$extensions".into(), Value::Object(exts));
    }
    Value::Object(out)
}

/// The design values as a DTCG 2025.10 file.
pub fn export(doc: &Value) -> Value {
    let empty = Map::new();
    let map = doc.as_object().unwrap_or(&empty);
    let all = modes::collections(map);
    let list: Vec<Tok> = map
        .get("tokens")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(|t| Tok { t, id: js::string(t.get("id")), coll: modes::collection_of(t).to_string() })
        .collect();
    let mut root = Map::new();
    for c in &all {
        let mut group = Map::new();
        if let Some(parent) = &c.extends {
            group.insert("$extends".into(), json!(format!("{{{parent}}}")));
            let root_id = modes::root_of(&all, &c.id);
            let Some(rc) = all.iter().find(|x| x.id == root_id) else { continue };
            for (tid, by_mode) in &c.overrides {
                let Some(tok) = list.iter().find(|x| x.id == *tid) else { continue };
                // The override as a token of its own: the first mode in $value (or the parent's), the rest in modes.
                let mut t = tok.t.clone();
                t.shift_remove("values");
                t.shift_remove("dark");
                for (m, v) in by_mode.as_object().into_iter().flatten() {
                    modes::put_mode_value(&mut t, rc, m, v);
                }
                let mut v = token_out(&Tok { t: &t, id: tok.id.clone(), coll: c.id.clone() }, rc, &list);
                let first_overridden = by_mode.get(rc.base()).is_some();
                v["$extensions"][EXT]["override"] = json!(if first_overridden { Value::Null } else { json!("modes") });
                if v["$extensions"][EXT]["override"].is_null() {
                    v["$extensions"][EXT].as_object_mut().map(|o| o.shift_remove("override"));
                }
                group.insert(tid.clone(), v);
            }
        } else {
            for tok in list.iter().filter(|x| x.coll == c.id) {
                group.insert(tok.id.clone(), token_out(tok, c, &list));
            }
            if group.is_empty() && c.id == COLOR && !modes::uses_modes(map) {
                continue;
            }
        }
        let mut meta = c.to_json();
        meta.as_object_mut().map(|o| o.shift_remove("overrides"));
        group.insert("$extensions".into(), json!({ EXT: { "collection": meta } }));
        root.insert(c.id.clone(), Value::Object(group));
    }
    let mut ext = Map::new();
    ext.insert("format".into(), json!("michelangelo-tokens/1"));
    ext.insert("listed".into(), json!(modes::uses_modes(map)));
    // Groups gather tokens by collection; this keeps the document's own order.
    ext.insert("order".into(), json!(list.iter().map(|t| t.id.clone()).collect::<Vec<_>>()));
    for k in ["theme", MODES, EXTENDED, COLLECTIONS] {
        if let Some(v) = map.get(k) {
            ext.insert(k.into(), v.clone());
        }
    }
    root.insert("$extensions".into(), json!({ EXT: ext }));
    Value::Object(root)
}

/// A token read from a file, before it joins the document.
struct In {
    path: Vec<String>,
    ty: Option<String>,
    node: Map<String, Value>,
    /// The group that `$extends` another (an extension), when the token is an override.
    extension: Option<String>,
}

fn walk(group: &Map<String, Value>, path: &mut Vec<String>, ty: Option<String>, extension: Option<String>, out: &mut Vec<In>) {
    let ty = group.get("$type").and_then(Value::as_str).map(str::to_string).or(ty);
    let extension = if path.len() == 1 && group.get("$extends").is_some() { path.first().cloned() } else { extension };
    for (k, v) in group {
        if k.starts_with('$') {
            continue;
        }
        let Some(m) = v.as_object() else { continue };
        path.push(k.clone());
        if m.contains_key("$value") {
            out.push(In {
                path: path.clone(),
                ty: m.get("$type").and_then(Value::as_str).map(str::to_string).or(ty.clone()),
                node: m.clone(),
                extension: extension.clone(),
            });
        } else {
            walk(m, path, ty.clone(), extension.clone(), out);
        }
        path.pop();
    }
}

fn clean_id(path: &[String]) -> String {
    let s: String = path.join("-").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "token".into()
    } else {
        s
    }
}

/// What came in, for the person or the agent.
#[derive(Debug, Default)]
pub struct Imported {
    pub doc: Value,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged: usize,
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
}

impl Imported {
    pub fn summary(&self) -> String {
        let mut lines = vec![format!(
            "토큰 가져옴: 새로 {}개, 바뀜 {}개, 같음 {}개, 건너뜀 {}개",
            self.added.len(),
            self.changed.len(),
            self.unchanged,
            self.skipped.len()
        )];
        lines.extend(self.skipped.iter().take(20).map(|s| format!("- 건너뜀 {s}")));
        lines.extend(self.warnings.iter().take(20).map(|s| format!("- {s}")));
        lines.join("\n")
    }
}

/// Reads a DTCG file into the document's tokens: tokens with the same id are replaced, others added.
/// With `replace`, tokens and collections not in the file are removed.
pub fn import(doc: &Value, file: &Value, replace: bool) -> Result<Imported, String> {
    let file = file.as_object().ok_or("DTCG 파일은 JSON 객체여야 합니다")?;
    let mut doc = doc.clone();
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let ours = file.get("$extensions").and_then(|e| e.get(EXT)).and_then(Value::as_object).cloned();
    let mut report = Imported::default();
    let mut found = Vec::new();
    walk(file, &mut Vec::new(), None, None, &mut found);

    // Collections: ours come back as they were; another tool's top groups all go into color.
    if let Some(o) = &ours {
        let listed = o.get(COLLECTIONS).cloned();
        match listed {
            Some(l) => {
                let mut list: Vec<Value> = if replace { vec![] } else { map.get(COLLECTIONS).and_then(Value::as_array).cloned().unwrap_or_default() };
                for c in l.as_array().into_iter().flatten() {
                    let id = c.get("id");
                    match list.iter().position(|x| x.get("id") == id) {
                        Some(i) => list[i] = c.clone(),
                        None => list.push(c.clone()),
                    }
                }
                map.insert(COLLECTIONS.into(), Value::Array(list));
            }
            None if replace => {
                map.shift_remove(COLLECTIONS);
            }
            None => {}
        }
        for k in ["theme", MODES, EXTENDED] {
            match o.get(k) {
                Some(v) => {
                    map.insert(k.into(), v.clone());
                }
                None if replace => {
                    map.shift_remove(k);
                }
                None => {}
            }
        }
    }
    let all = modes::collections(map);
    let coll_for = |p: &In| -> String {
        let top = p.path.first().cloned().unwrap_or_default();
        if ours.is_some() && all.iter().any(|c| c.id == top) {
            top
        } else {
            COLOR.to_string()
        }
    };
    let id_for = |p: &In| -> String {
        if ours.is_some() && p.path.len() == 2 {
            p.path[1].clone()
        } else {
            clean_id(&p.path)
        }
    };
    // Aliases point at paths; each path becomes the id of its token.
    let ids: Vec<(String, String)> = found.iter().filter(|p| p.extension.is_none()).map(|p| (p.path.join("."), id_for(p))).collect();
    let alias = |v: &Value| -> Option<Result<Value, String>> {
        let s = v.as_str()?.trim();
        let inner = s.strip_prefix('{')?.strip_suffix('}')?;
        Some(ids.iter().find(|(p, _)| p == inner).map(|(_, id)| json!(format!("var(--token-{id})"))).ok_or_else(|| format!("없는 토큰을 가리킵니다 ({s})")))
    };
    let mut tokens: Vec<Value> = if replace { vec![] } else { map.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default() };
    let old_tokens: Vec<Value> = map.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut overrides: Vec<(String, String, Map<String, Value>)> = Vec::new();
    for p in &found {
        let at = p.path.join(".");
        let ext = p.node.get("$extensions").and_then(|e| e.get(EXT)).and_then(Value::as_object).cloned().unwrap_or_default();
        let Some(ty) = p.ty.as_deref() else {
            report.skipped.push(format!("{at}: $type이 없습니다"));
            continue;
        };
        let (kind, unitless) = match ty {
            "color" => ("color", false),
            "dimension" => ("number", false),
            "number" | "fontWeight" => ("number", true),
            "string" | "fontFamily" | "duration" | "cubicBezier" => ("string", false),
            other => {
                report.skipped.push(format!("{at}: {other} 타입은 아직 읽지 못합니다"));
                continue;
            }
        };
        let kind = if ext.get("kind").and_then(Value::as_str) == Some("string") { "string" } else { kind };
        // One DTCG value as this format keeps it.
        let read = |v: &Value, css: Option<&Value>| -> Result<Value, String> {
            if let Some(a) = alias(v) {
                return a;
            }
            match ty {
                "color" => {
                    let parsed = css_color(v).ok_or("색으로 읽을 수 없습니다")?;
                    // The exact CSS text comes back when it is still the same color.
                    Ok(match css.and_then(Value::as_str) {
                        Some(c) if color::parse(c).zip(color::parse(&parsed)).is_some_and(|(a, b)| a.same(&b)) || !v.is_object() => json!(c),
                        _ => json!(parsed),
                    })
                }
                "dimension" => {
                    if let Some(raw) = css {
                        return Ok(raw.clone());
                    }
                    let (n, unit) = match v {
                        Value::Object(o) => (o.get("value").cloned().unwrap_or(Value::Null), o.get("unit").and_then(Value::as_str).unwrap_or("px").to_string()),
                        Value::String(s) => {
                            let unit = if s.trim().ends_with("rem") { "rem" } else { "px" };
                            (json!(js::number_from_str(s.trim().trim_end_matches(unit))), unit.to_string())
                        }
                        other => (other.clone(), "px".into()),
                    };
                    let f = js::finite(Some(&n)).ok_or("dimension 값이 숫자가 아닙니다")?;
                    Ok(if unit == "rem" { json!(f * 16.0) } else { n })
                }
                "number" | "fontWeight" => js::finite(Some(v)).map(|_| v.clone()).ok_or_else(|| "숫자가 아닙니다".into()),
                "fontFamily" => Ok(match v {
                    Value::Array(a) => json!(a
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.to_string() })
                        .collect::<Vec<_>>()
                        .join(", ")),
                    other => other.clone(),
                }),
                "duration" => match v {
                    Value::Object(o) => Ok(json!(format!("{}{}", js::string(o.get("value")), js::string(o.get("unit"))))),
                    other => Ok(other.clone()),
                },
                "cubicBezier" => match v.as_array() {
                    Some(a) => Ok(json!(format!("cubic-bezier({})", a.iter().map(|x| js::string(Some(x))).collect::<Vec<_>>().join(", ")))),
                    None => Ok(v.clone()),
                },
                _ => Ok(v.clone()),
            }
        };
        let value = match read(p.node.get("$value").unwrap_or(&Value::Null), ext.get("css").or(ext.get("raw"))) {
            Ok(v) => v,
            Err(e) => {
                report.skipped.push(format!("{at}: {e}"));
                continue;
            }
        };
        let mut by_mode = Map::new();
        for (m, mv) in ext.get("modes").and_then(Value::as_object).into_iter().flatten() {
            let (dv, css) = match mv.as_object().filter(|o| o.contains_key("$value")) {
                Some(o) => (o["$value"].clone(), o.get("css").cloned()),
                None => (mv.clone(), None),
            };
            match read(&dv, css.as_ref()) {
                Ok(v) => {
                    by_mode.insert(m.clone(), v);
                }
                Err(e) => report.skipped.push(format!("{at} ({m} 모드): {e}")),
            }
        }
        let id = id_for(p);
        if let Some(extension) = &p.extension {
            let mut o = Map::new();
            if ext.get("override").and_then(Value::as_str) != Some("modes") {
                o.insert("__first".into(), value);
            }
            o.extend(by_mode);
            overrides.push((extension.clone(), id, o));
            continue;
        }
        let coll = coll_for(p);
        let Some(c) = all.iter().find(|c| c.id == coll) else { continue };
        let mut t = Map::new();
        t.insert("id".into(), json!(id));
        t.insert("name".into(), ext.get("name").cloned().unwrap_or_else(|| json!(if ours.is_some() { id.clone() } else { p.path.join("/") })));
        t.insert("kind".into(), json!(kind));
        if coll != COLOR {
            t.insert("collection".into(), json!(coll));
        }
        if unitless {
            t.insert("unit".into(), json!(""));
        }
        t.insert("value".into(), value);
        let dark_in_values = ext.get("darkInValues").is_some();
        for (m, v) in &by_mode {
            if c.modes.contains(m) {
                if dark_in_values && m == "dark" {
                    let mut values = t.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
                    values.insert(m.clone(), v.clone());
                    t.insert("values".into(), Value::Object(values));
                } else {
                    modes::put_mode_value(&mut t, c, m, v);
                }
            } else {
                report.warnings.push(format!("{at}: 컬렉션 {coll}에 없는 모드 {m}의 값은 뺐습니다"));
            }
        }
        if let Some(d) = p.node.get("$description").and_then(Value::as_str) {
            t.insert("description".into(), json!(d));
        }
        let others: Map<String, Value> = p
            .node
            .get("$extensions")
            .and_then(Value::as_object)
            .map(|e| e.iter().filter(|(k, _)| *k != EXT).map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        if !others.is_empty() {
            t.insert("extensions".into(), Value::Object(others));
        }
        let t = Value::Object(t);
        match old_tokens.iter().find(|x| x.get("id").is_some_and(|x| x == id.as_str())) {
            Some(old) if *old == t => report.unchanged += 1,
            Some(_) => report.changed.push(id.clone()),
            None => report.added.push(id.clone()),
        }
        let keep = old_tokens.iter().find(|x| **x == t).cloned().unwrap_or(t);
        match tokens.iter().position(|x| x.get("id").is_some_and(|x| x == id.as_str())) {
            Some(i) => tokens[i] = keep,
            None => tokens.push(keep),
        }
    }
    if let Some(order) = ours.as_ref().and_then(|o| o.get("order")).and_then(Value::as_array) {
        let at = |t: &Value| order.iter().position(|o| Some(o) == t.get("id")).unwrap_or(usize::MAX);
        tokens.sort_by_key(at);
    }
    if tokens.is_empty() {
        map.shift_remove("tokens");
    } else {
        map.insert("tokens".into(), Value::Array(tokens));
    }
    // Overrides go into their extension, written in the root collection's modes.
    if !overrides.is_empty() {
        let all = modes::collections(map);
        let mut list: Vec<Value> = map.get(COLLECTIONS).and_then(Value::as_array).cloned().unwrap_or_default();
        for (ext, tid, mut by_mode) in overrides {
            let Some(rc) = all.iter().find(|c| c.id == modes::root_of(&all, &ext)) else { continue };
            if let Some(first) = by_mode.shift_remove("__first") {
                by_mode.insert(rc.base().to_string(), first);
                let mut pairs: Vec<(String, Value)> = std::mem::take(&mut by_mode).into_iter().collect();
                pairs.sort_by_key(|(m, _)| rc.modes.iter().position(|x| x == m));
                by_mode = pairs.into_iter().collect();
            }
            let Some(entry) = list.iter_mut().filter_map(Value::as_object_mut).find(|c| c.get("id").is_some_and(|x| x == ext.as_str())) else {
                report.skipped.push(format!("{ext}.{tid}: 확장 컬렉션 정보가 없습니다"));
                continue;
            };
            let mut o = entry.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default();
            o.insert(tid, Value::Object(by_mode));
            entry.insert("overrides".into(), Value::Object(o));
        }
        map.insert(COLLECTIONS.into(), Value::Array(list));
    }
    if ours.as_ref().is_some_and(|o| o.get("listed") == Some(&json!(false))) && !map.get(COLLECTIONS).and_then(Value::as_array).is_some_and(|l| !l.is_empty()) {
        map.shift_remove(COLLECTIONS);
    }
    report.doc = doc;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_dimensions_follow_the_standard() {
        let doc = json!({ "version": 2, "nodes": [], "tokens": [
            { "id": "brand", "name": "Brand", "kind": "color", "value": "#3355FF", "dark": "rgba(0, 0, 0, .5)" },
            { "id": "space", "name": "space", "kind": "number", "value": 8 },
            { "id": "link", "name": "Link", "kind": "color", "value": "var(--token-brand)" }
        ] });
        let out = export(&doc);
        assert_eq!(out["color"]["brand"]["$value"], json!({ "colorSpace": "srgb", "components": [0.2, 0.3333, 1.0], "hex": "#3355ff" }));
        assert_eq!(out["color"]["brand"]["$extensions"][EXT]["css"], "#3355FF");
        assert_eq!(out["color"]["space"]["$value"], json!({ "value": 8, "unit": "px" }));
        assert!(out["color"]["space"]["$value"]["value"].is_u64(), "numbers stay numbers");
        assert_eq!(out["color"]["link"]["$value"], "{color.brand}");
        let back = import(&json!({ "version": 2, "nodes": [] }), &out, true).unwrap();
        assert_eq!(back.doc["tokens"], doc["tokens"]);
    }

    #[test]
    fn other_tools_files_are_read_group_by_group() {
        let file = json!({
            "base": { "$type": "color", "blue": { "$value": { "colorSpace": "srgb", "components": [0, 0.4, 0.8], "alpha": 0.5 } } },
            "size": { "$type": "dimension", "md": { "$value": { "value": 1, "unit": "rem" }, "$description": "Medium" } },
            "font": { "body": { "$type": "fontFamily", "$value": ["Pretendard", "Apple SD Gothic Neo"] } },
            "alias": { "$type": "color", "primary": { "$value": "{base.blue}", "$extensions": { "com.figma.scopes": ["ALL_FILLS"] } } },
            "shadow": { "$type": "shadow", "sm": { "$value": {} } }
        });
        let r = import(&json!({ "version": 2, "nodes": [] }), &file, false).unwrap();
        let t = r.doc["tokens"].as_array().unwrap();
        assert_eq!(t[0], json!({ "id": "base-blue", "name": "base/blue", "kind": "color", "value": "rgba(0, 102, 204, 0.5)" }));
        assert_eq!(t[1]["value"], json!(16.0));
        assert_eq!(t[1]["description"], "Medium");
        assert_eq!(t[2]["value"], "Pretendard, \"Apple SD Gothic Neo\"");
        assert_eq!(t[3]["value"], "var(--token-base-blue)");
        assert_eq!(t[3]["extensions"], json!({ "com.figma.scopes": ["ALL_FILLS"] }));
        assert_eq!(r.skipped.len(), 1);
    }
}
