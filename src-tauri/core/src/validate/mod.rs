//! Reading a design file: JSON parsing, migration of older formats, validation with JSON paths and
//! fixes, and the warnings that do not stop a file from loading.

pub mod motion;

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::doc::layers_of;
use crate::js;
use crate::layout::{layout_issues, layout_warnings};
use crate::media::media_errors;
use crate::tokens::{missing_token_refs, token_issues};

pub const TYPES: [&str; 9] = ["frame", "rectangle", "ellipse", "text", "image", "video", "lottie", "rive", "instance"];
pub const PROP_TYPES: [&str; 5] = ["variant", "text", "boolean", "swap", "slot"];

/// A file is invalid in a way the checks below cannot describe field by field (the editor's
/// TypeScript stopped with a type error here); the message names the field instead.
type Stop = String;

fn is_values(v: Option<&Value>) -> bool {
    v.and_then(Value::as_object).is_some_and(|m| m.values().all(Value::is_string))
}

fn is_type(node: &Map<String, Value>, t: &str) -> bool {
    node.get("type").is_some_and(|k| k == t)
}

fn label(main: &Map<String, Value>) -> String {
    js::string(js::nullish(main.get("name")).or(main.get("id")))
}

/// A key that treats equal JavaScript values alike (5 and 5.0, missing and missing).
fn id_key(v: Option<&Value>) -> String {
    match v {
        None => "u".into(),
        Some(Value::Number(n)) => format!("n{}", js::num(n.as_f64().unwrap_or(f64::NAN))),
        Some(Value::String(s)) => format!("s{s}"),
        Some(other) => format!("j{}", js::stringify(other, 0)),
    }
}

/// `list ?? []` followed by an array method: a value that is not an array stops validation.
fn array_or_stop<'a>(v: Option<&'a Value>, at: &str) -> Result<&'a [Value], Stop> {
    match js::nullish(v) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(format!("{at}: 배열이어야 합니다")),
    }
}

struct Validator<'a> {
    errors: Vec<String>,
    seen: HashSet<String>,
    page_ids: HashSet<String>,
    context_ids: HashSet<String>,
    mains: Vec<(String, &'a Map<String, Value>)>,
    instances: Vec<(&'a Map<String, Value>, String)>,
}

impl<'a> Validator<'a> {
    fn add_context_id(&mut self, id: Option<&Value>, where_: &str) {
        match id.and_then(Value::as_str) {
            Some(id) if !id.is_empty() && !id.contains("::") => {
                if !self.context_ids.insert(id.to_string()) {
                    self.errors.push(format!("{where_}: id 중복 \"{id}\""));
                }
            }
            _ => self.errors.push(format!("{where_}: id가 필요합니다 (\"::\" 없이)")),
        }
    }

    fn main(&self, id: &Value) -> Option<&'a Map<String, Value>> {
        let key = id_key(Some(id));
        self.mains.iter().find(|(k, _)| *k == key).map(|(_, m)| *m)
    }

    /// Checks property values against the main's variant properties.
    fn check_values(&mut self, main: &Map<String, Value>, values: Option<&Value>, where_: &str) -> Result<(), Stop> {
        let Some(values) = values else { return Ok(()) };
        if !is_values(Some(values)) {
            self.errors.push(format!("{where_}: values는 문자열 값을 가진 객체여야 합니다"));
            return Ok(());
        }
        let props = array_or_stop(main.get("props"), &format!("컴포넌트 {}.props", js::string(main.get("id"))))?;
        let axes: Vec<&Map<String, Value>> = props.iter().filter_map(Value::as_object).filter(|p| is_type(p, "variant")).collect();
        for (name, v) in js::entries(values.as_object().expect("values")) {
            match axes.iter().find(|p| p.get("name").is_some_and(|n| n == name.as_str())) {
                None => self.errors.push(format!("{where_}: \"{name}\"은 {}의 베리언트 속성이 아닙니다", label(main))),
                Some(axis) => {
                    if let Some(list) = axis.get("values").and_then(Value::as_array) {
                        if !list.contains(v) {
                            self.errors.push(format!("{where_}: \"{name}\"에 \"{}\" 값이 없습니다", js::string(Some(v))));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn visit_component(&mut self, node: &'a Map<String, Value>, where_: &str) -> Result<(), Stop> {
        let layers = layers_of(node, where_)?;
        if let Some(props) = node.get("props") {
            match props.as_array() {
                None => self.errors.push(format!("{where_}: props는 배열이어야 합니다")),
                Some(props) => {
                    for (i, p) in props.iter().enumerate() {
                        let at = format!("{where_}.props[{i}]");
                        let Some(p) = p.as_object().filter(|p| p.get("id").is_some_and(Value::is_string) && p.get("name").is_some_and(Value::is_string)) else {
                            self.errors.push(format!("{at}: id, name, type이 필요합니다"));
                            continue;
                        };
                        let kind = p.get("type").and_then(Value::as_str).filter(|t| PROP_TYPES.contains(t));
                        let Some(kind) = kind else {
                            self.errors.push(format!("{at}: type은 {} 중 하나여야 합니다", PROP_TYPES.join(", ")));
                            continue;
                        };
                        let before = &props[..i];
                        let id = p["id"].as_str().unwrap_or_default();
                        let name = p["name"].as_str().unwrap_or_default();
                        if before.iter().any(|q| q.get("id").is_some_and(|x| x == id)) {
                            self.errors.push(format!("{at}: id 중복 \"{id}\""));
                        }
                        if before.iter().any(|q| q.get("name").is_some_and(|x| x == name)) {
                            self.errors.push(format!("{at}: 속성 이름 중복 \"{name}\""));
                        }
                        if p.get("preferred").is_some_and(|v| !v.as_array().is_some_and(|a| a.iter().all(Value::is_string))) {
                            self.errors.push(format!("{at}: preferred는 컴포넌트 id 배열이어야 합니다"));
                        }
                        if kind == "variant" {
                            match p.get("values").and_then(Value::as_array) {
                                Some(values) if !values.is_empty() && values.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty())) => {
                                    let unique: HashSet<&str> = values.iter().filter_map(Value::as_str).collect();
                                    if unique.len() != values.len() {
                                        self.errors.push(format!("{at}: values에 같은 값이 두 번 있습니다"));
                                    }
                                }
                                _ => self.errors.push(format!("{at}: variant 속성에는 values(비어 있지 않은 문자열 배열)가 필요합니다")),
                            }
                            continue;
                        }
                        let Some(layer_id) = p.get("layer").and_then(Value::as_str) else {
                            self.errors.push(format!("{at}: {kind} 속성에는 layer가 필요합니다"));
                            continue;
                        };
                        // Layers inside a nested instance (`<instance>::<layer>`) are checked when that main is read.
                        if layer_id.contains("::") {
                            continue;
                        }
                        match layers.iter().find(|l| l.get("id").is_some_and(|x| x == layer_id)) {
                            None => self.errors.push(format!("{at}: layer \"{layer_id}\"가 이 컴포넌트 안에 없습니다")),
                            Some(layer) => {
                                let t = layer.get("type");
                                let is = |name: &str| t.is_some_and(|t| t == name);
                                if kind == "text" && !is("text") {
                                    self.errors.push(format!("{at}: text 속성은 text 레이어에 연결해야 합니다"));
                                } else if kind == "swap" && !is("instance") {
                                    self.errors.push(format!("{at}: swap 속성은 instance 레이어에 연결해야 합니다"));
                                } else if kind == "slot" && !is("frame") {
                                    self.errors.push(format!("{at}: slot 속성은 frame 레이어에 연결해야 합니다"));
                                }
                            }
                        }
                    }
                }
            }
        }
        self.check_values(node, node.get("values"), &format!("{where_}.values"))?;
        let has_axes = node.get("props").and_then(Value::as_array).is_some_and(|p| p.iter().any(|p| p.get("type").is_some_and(|t| t == "variant")));
        let Some(variants) = node.get("variants") else { return Ok(()) };
        let Some(variants) = variants.as_array() else {
            self.errors.push(format!("{where_}: variants는 배열이어야 합니다"));
            return Ok(());
        };
        if !variants.is_empty() && !has_axes {
            self.errors.push(format!("{where_}: variants가 있으면 props에 variant 속성이 필요합니다"));
        }
        for (i, v) in variants.iter().enumerate() {
            let at = format!("{where_}.variants[{i}]");
            let Some(v) = v.as_object() else {
                self.errors.push(format!("{at}: id와 values가 필요합니다"));
                continue;
            };
            self.add_context_id(v.get("id"), &at);
            if has_axes && !is_values(v.get("values")) {
                self.errors.push(format!("{at}: values가 필요합니다"));
            } else {
                self.check_values(node, v.get("values"), &format!("{at}.values"))?;
            }
            if v.get("overrides").is_some_and(|o| !o.is_object()) {
                self.errors.push(format!("{at}: overrides는 객체여야 합니다"));
            }
        }
        if has_axes && self.errors.is_empty() {
            // Each variant is found by its values, so no two may share a combination.
            let props = node["props"].as_array().expect("props");
            let axes: Vec<&Map<String, Value>> = props.iter().filter_map(Value::as_object).filter(|p| is_type(p, "variant")).collect();
            let own: Vec<String> = axes
                .iter()
                .map(|a| {
                    let name = a["name"].as_str().unwrap_or_default();
                    js::string(js::nullish(node.get("values").and_then(|v| v.get(name))).or_else(|| a.get("values").and_then(|v| v.get(0))))
                })
                .collect();
            let combo = |values: Option<&Value>| {
                axes.iter()
                    .zip(&own)
                    .map(|(a, fallback)| {
                        let name = a["name"].as_str().unwrap_or_default();
                        let v = js::nullish(values.and_then(|v| v.get(name))).map(|v| js::string(Some(v))).unwrap_or_else(|| fallback.clone());
                        format!("{name}={v}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut seen: Vec<(String, String)> = vec![(combo(None), js::string(node.get("id")))];
            for (i, v) in variants.iter().enumerate() {
                let key = combo(v.get("values"));
                match seen.iter().find(|(k, _)| *k == key) {
                    Some((_, owner)) => self.errors.push(format!("{where_}.variants[{i}]: \"{key}\" 조합이 {owner}와 같습니다")),
                    None => seen.push((key, js::string(v.get("id")))),
                }
            }
        }
        Ok(())
    }

    fn visit(&mut self, value: &'a Value, where_: &str, top_level: bool) -> Result<(), Stop> {
        let Some(node) = value.as_object() else {
            self.errors.push(format!("{where_}: 노드는 객체여야 합니다"));
            return Ok(());
        };
        match node.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => {
                if id.contains("::") {
                    self.errors.push(format!("{where_}: id에 \"::\"를 쓸 수 없습니다"));
                } else if !self.seen.insert(id.to_string()) {
                    self.errors.push(format!("{where_}: id 중복 \"{id}\""));
                }
            }
            _ => self.errors.push(format!("{where_}: id가 필요합니다")),
        }
        let kind = node.get("type").and_then(Value::as_str).filter(|t| TYPES.contains(t));
        if kind.is_none() {
            self.errors.push(format!("{where_}: type은 {} 중 하나여야 합니다", TYPES.join(", ")));
        }
        for key in ["x", "y", "width", "height"] {
            if js::finite(node.get(key)).is_none() {
                self.errors.push(format!("{where_}: {key}는 숫자여야 합니다"));
            }
        }
        self.errors.extend(layout_issues(node, where_).errors);
        let instance = kind == Some("instance");
        if instance && !node.get("componentId").is_some_and(Value::is_string) {
            self.errors.push(format!("{where_}: instance에는 componentId가 필요합니다"));
        }
        if node.get("overrides").is_some_and(|o| !o.is_object()) {
            self.errors.push(format!("{where_}: overrides는 객체여야 합니다"));
        }
        if node.get("slot").is_some_and(|s| !s.is_string()) {
            self.errors.push(format!("{where_}: slot은 문자열이어야 합니다"));
        }
        if node.get("ariaLabel").is_some_and(|s| !s.is_string()) {
            self.errors.push(format!("{where_}: ariaLabel은 문자열이어야 합니다"));
        }
        if node.get("description").is_some_and(|s| !s.is_string()) {
            self.errors.push(format!("{where_}: description은 문자열이어야 합니다"));
        }
        self.errors.extend(motion::motion_errors(node, where_, top_level));
        if kind.is_some_and(crate::media::is_media) && node.get("src").is_some_and(|s| !s.is_string()) {
            return Err(format!("{where_}.src: 문자열이어야 합니다"));
        }
        self.errors.extend(media_errors(node, where_));
        if instance {
            self.instances.push((node, where_.to_string()));
        } else if node.contains_key("expose") {
            self.errors.push(format!("{where_}: expose는 instance에만 쓸 수 있습니다"));
        }
        if js::truthy(node.get("component")) {
            let key = id_key(node.get("id"));
            match self.mains.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = node,
                None => self.mains.push((key, node)),
            }
            self.visit_component(node, where_)?;
        } else if node.contains_key("variants") || node.contains_key("props") {
            self.errors.push(format!("{where_}: variants와 props는 메인 컴포넌트(\"component\": true)에만 쓸 수 있습니다"));
        }
        if let Some(page) = node.get("page") {
            if !top_level {
                self.errors.push(format!("{where_}: page는 최상위 레이어에만 쓸 수 있습니다"));
            } else if !page.as_str().is_some_and(|p| self.page_ids.contains(p)) {
                self.errors.push(format!("{where_}: page \"{}\"가 pages에 없습니다", js::string(Some(page))));
            }
        }
        if let Some(breakpoints) = node.get("breakpoints") {
            match breakpoints.as_array().filter(|_| top_level && kind == Some("frame")) {
                None => self.errors.push(format!("{where_}: breakpoints는 최상위 frame의 배열로만 쓸 수 있습니다")),
                Some(list) => {
                    for (i, bp) in list.iter().enumerate() {
                        let at = format!("{where_}.breakpoints[{i}]");
                        match bp.as_object() {
                            Some(b) if b.get("name").is_some_and(Value::is_string) && js::finite(b.get("width")).is_some() => {
                                self.add_context_id(b.get("id"), &at)
                            }
                            _ => self.errors.push(format!("{at}: id, name, width가 필요합니다")),
                        }
                        if bp.is_null() {
                            return Err(format!("{at}: 객체여야 합니다"));
                        }
                        if bp.get("overrides").is_some_and(|o| !o.is_object()) {
                            self.errors.push(format!("{at}: overrides는 객체여야 합니다"));
                        }
                    }
                }
            }
        }
        if let Some(children) = node.get("children") {
            // An instance's children are its slot content.
            match children.as_array().filter(|_| kind == Some("frame") || instance) {
                None => self.errors.push(format!("{where_}: children은 frame 또는 instance(슬롯 내용)의 배열로만 쓸 수 있습니다")),
                Some(list) => {
                    for (i, c) in list.iter().enumerate() {
                        self.visit(c, &format!("{where_}.children[{i}]"), false)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn check_variant(&mut self, owner: &Map<String, Value>, key: &str, main: Option<&Map<String, Value>>, where_: &str) -> Result<(), Stop> {
        let Some(id) = owner.get(key) else { return Ok(()) };
        if key == "hoverVariant" && id.is_object() {
            if let Some(main) = main {
                self.check_values(main, Some(id), &format!("{where_}.hoverVariant"))?;
            }
            return Ok(());
        }
        let Some(id) = id.as_str() else {
            self.errors.push(format!("{where_}: {key}는 문자열이어야 합니다"));
            return Ok(());
        };
        if let Some(main) = main {
            let variants = array_or_stop(main.get("variants"), &format!("컴포넌트 {}.variants", js::string(main.get("id"))))?;
            if !variants.iter().any(|v| v.get("id").is_some_and(|x| x == id)) {
                self.errors.push(format!("{where_}: {key} \"{id}\"는 {}의 variants에 없습니다", label(main)));
            }
        }
        Ok(())
    }

    /// Variant references of interactions: an id of one of the main's variants, or values of its variant properties.
    fn check_interactions(&mut self, owner: &Map<String, Value>, main: Option<&Map<String, Value>>, where_: &str) -> Result<(), Stop> {
        let (Some(main), Some(list)) = (main, owner.get("interactions").and_then(Value::as_array)) else { return Ok(()) };
        for (i, ix) in list.iter().enumerate() {
            let Some(ix) = ix.as_object() else { continue };
            for key in ["from", "to"] {
                let at = format!("{where_}.interactions[{i}].{key}");
                let Some(r) = ix.get(key) else { continue };
                if let Some(r) = r.as_str() {
                    let variants = array_or_stop(main.get("variants"), &format!("컴포넌트 {}.variants", js::string(main.get("id"))))?;
                    if !variants.iter().any(|v| v.get("id").is_some_and(|x| x == r)) {
                        self.errors.push(format!("{at}: \"{r}\"는 {}의 variants에 없습니다", label(main)));
                    }
                } else {
                    self.check_values(main, Some(r), &at)?;
                }
            }
        }
        Ok(())
    }

    fn check_references(&mut self) -> Result<(), Stop> {
        for (_, main) in self.mains.clone() {
            let at = format!("컴포넌트 {}", js::string(main.get("id")));
            self.check_variant(main, "hoverVariant", Some(main), &at)?;
            self.check_interactions(main, Some(main), &at)?;
        }
        for (node, where_) in self.instances.clone() {
            let main = self.main(js::nullish(node.get("componentId")).unwrap_or(&json!("")));
            self.check_variant(node, "variant", main, &where_)?;
            self.check_variant(node, "hoverVariant", main, &where_)?;
            self.check_interactions(node, main, &where_)?;
            if node.contains_key("variant") && node.contains_key("values") {
                self.errors.push(format!("{where_}: variant와 values는 함께 쓸 수 없습니다"));
            }
            match main {
                Some(main) => self.check_values(main, node.get("values"), &format!("{where_}.values"))?,
                None => {
                    if node.contains_key("values") && !is_values(node.get("values")) {
                        self.errors.push(format!("{where_}: values는 문자열 값을 가진 객체여야 합니다"));
                    }
                }
            }
            let slot_content = match node.get("children") {
                Some(Value::Array(c)) => !c.is_empty(),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            };
            if let Some(main) = main.filter(|_| slot_content) {
                let props = array_or_stop(main.get("props"), &format!("컴포넌트 {}.props", js::string(main.get("id"))))?;
                if !props.iter().any(|p| p.get("type").is_some_and(|t| t == "slot")) {
                    self.errors.push(format!("{where_}: children(슬롯 내용)은 slot 속성이 있는 컴포넌트의 인스턴스에만 쓸 수 있습니다"));
                }
            }
            if let Some(overrides) = node.get("overrides").and_then(Value::as_object) {
                for (key, o) in js::entries(overrides) {
                    let at = format!("{where_}.overrides.{key}");
                    match o.as_object() {
                        None => self.errors.push(format!("{at}: 객체여야 합니다")),
                        Some(o) if o.get("componentId").is_some_and(|c| !c.is_string()) => self.errors.push(format!("{at}: componentId는 문자열이어야 합니다")),
                        Some(o) if o.contains_key("values") && !is_values(o.get("values")) => {
                            self.errors.push(format!("{at}: values는 문자열 값을 가진 객체여야 합니다"))
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        Ok(())
    }
}

fn check_nodes<'a>(v: &mut Validator<'a>, doc: &'a Map<String, Value>, nodes: &'a [Value]) -> Result<(), Stop> {
    for (i, n) in nodes.iter().enumerate() {
        v.visit(n, &format!("nodes[{i}]"), true)?;
    }
    if doc.get("reducedMotion").is_some_and(|r| !r.as_str().is_some_and(|r| ["user", "ignore", "always"].contains(&r))) {
        v.errors.push("reducedMotion은 user, ignore, always 중 하나여야 합니다".into());
    }
    v.errors.extend(motion::page_transition_errors(doc.get("pageTransition"), "pageTransition"));
    v.check_references()
}

/// Every problem that makes the document invalid, in the editor's order.
pub fn validate_doc(value: &Value) -> Vec<String> {
    let Some(doc) = value.as_object() else { return vec!["문서는 객체여야 합니다".into()] };
    let mut errors = token_issues(doc).errors;
    errors.extend(crate::library::notes::note_errors(doc));
    errors.extend(crate::review::status_errors(doc));
    errors.extend(crate::review::requests::errors(doc));
    errors.extend(crate::code::code_errors(doc));
    let mut v = Validator { errors, seen: HashSet::new(), page_ids: HashSet::new(), context_ids: HashSet::new(), mains: vec![], instances: vec![] };
    if doc.get("version").and_then(Value::as_f64) != Some(2.0) {
        v.errors.push("version은 2여야 합니다".into());
    }
    let Some(nodes) = doc.get("nodes").and_then(Value::as_array) else {
        v.errors.push("nodes는 배열이어야 합니다".into());
        return v.errors;
    };
    if let Some(pages) = doc.get("pages") {
        match pages.as_array() {
            None => v.errors.push("pages는 배열이어야 합니다".into()),
            Some(pages) => {
                for (i, p) in pages.iter().enumerate() {
                    match p.as_object().and_then(|p| p.get("id")?.as_str().filter(|id| !id.is_empty()).filter(|_| p.get("name").is_some_and(Value::is_string)))
                    {
                        None => v.errors.push(format!("pages[{i}]: id와 name이 필요합니다")),
                        Some(id) => {
                            if !v.page_ids.insert(id.to_string()) {
                                v.errors.push(format!("pages[{i}]: id 중복 \"{id}\""));
                            }
                        }
                    }
                }
            }
        }
    }
    match check_nodes(&mut v, doc, nodes) {
        Ok(()) => v.errors,
        Err(stop) => vec![stop],
    }
}

/// Version 1 files had one fixed page; it becomes a single top-level frame. Variants from before
/// variant properties become values of one "State" property, and a variant given only a name
/// ("Size=Large, State=Hover", or a value of the only variant property) gets the matching `values`.
pub fn migrate(raw: Value) -> Value {
    if raw.get("version").and_then(Value::as_f64) == Some(1.0) && js::truthy(raw.get("page")) && raw.get("nodes").is_some_and(Value::is_array) {
        let page = &raw["page"];
        let mut frame = Map::new();
        for (k, v) in [("id", json!("page-root")), ("type", json!("frame")), ("name", json!("Page")), ("x", json!(0)), ("y", json!(0))] {
            frame.insert(k.into(), v);
        }
        for k in ["width", "height"] {
            if let Some(v) = page.get(k) {
                frame.insert(k.into(), v.clone());
            }
        }
        let mut style = Map::new();
        if let Some(bg) = page.get("background") {
            style.insert("background".into(), bg.clone());
        }
        frame.insert("style".into(), Value::Object(style));
        frame.insert("children".into(), raw["nodes"].clone());
        return json!({ "version": 2, "nodes": [Value::Object(frame)] });
    }
    let mut raw = raw;
    if let Some(nodes) = raw.as_object_mut().and_then(|d| d.get_mut("nodes")).and_then(Value::as_array_mut) {
        nodes.iter_mut().for_each(fix_variants);
    }
    raw
}

fn fix_variants(node: &mut Value) {
    let Some(map) = node.as_object_mut() else { return };
    if let Some(children) = map.get_mut("children").and_then(Value::as_array_mut) {
        children.iter_mut().for_each(fix_variants);
    }
    let legacy = js::truthy(map.get("component"))
        && map
            .get("variants")
            .and_then(Value::as_array)
            .is_some_and(|v| v.iter().any(|v| v.as_object().is_some_and(|v| !v.contains_key("values") && v.get("name").is_some_and(Value::is_string))));
    if legacy {
        migrate_variants(map);
    }
}

fn migrate_variants(main: &mut Map<String, Value>) {
    let mut props: Vec<Value> = main.get("props").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut axes: Vec<usize> = props.iter().enumerate().filter(|(_, p)| p.as_object().is_some_and(|p| is_type(p, "variant"))).map(|(i, _)| i).collect();
    if axes.is_empty() {
        let name = if props.iter().any(|p| p.get("name").is_some_and(|n| n == "State")) { "Variant" } else { "State" };
        let main_id = js::string(main.get("id"));
        let id = if props.iter().any(|p| p.get("id").is_some_and(|x| *x == json!(format!("{main_id}-state")))) {
            format!("{main_id}-state-{}", props.len())
        } else {
            format!("{main_id}-state")
        };
        props.insert(0, json!({ "id": id, "name": name, "type": "variant", "values": ["Default"] }));
        axes = vec![0];
    }
    let add = |props: &mut Vec<Value>, axis: usize, value: &str| {
        let p = props[axis].as_object_mut().expect("axis");
        if !p.get("values").is_some_and(Value::is_array) {
            p.insert("values".into(), json!([]));
        }
        let list = p.get_mut("values").and_then(Value::as_array_mut).expect("values");
        if !list.iter().any(|v| v == value) {
            list.push(json!(value));
        }
    };
    let axis_name = |props: &[Value], axis: usize| js::string(props[axis].get("name"));
    let mut variants = main.get("variants").and_then(Value::as_array).cloned().unwrap_or_default();
    for v in variants.iter_mut() {
        let Some(map) = v.as_object_mut() else { continue };
        if map.contains_key("values") {
            continue;
        }
        let Some(name) = map.get("name").and_then(Value::as_str).map(str::to_string) else { continue };
        map.shift_remove("name");
        let mut values = Map::new();
        if name.contains('=') {
            for part in name.split(',') {
                let mut pieces = part.split('=').map(js::trim);
                let key = pieces.next().unwrap_or_default().to_string();
                let val = pieces.next().map(str::to_string);
                let axis = axes.iter().copied().find(|a| props[*a].get("name").is_some_and(|n| *n == json!(key)));
                if let (Some(axis), Some(val)) = (axis, val.filter(|v| !v.is_empty())) {
                    add(&mut props, axis, &val);
                    values.insert(key, json!(val));
                }
            }
        } else if axes.len() == 1 {
            add(&mut props, axes[0], &name);
            values.insert(axis_name(&props, axes[0]), json!(name));
        }
        map.insert("values".into(), Value::Object(values));
    }
    main.insert("props".into(), Value::Array(props));
    main.insert("variants".into(), Value::Array(variants));
}

/// Problems that do not stop the file from loading, such as a number token written as a string.
pub fn doc_warnings(doc: &Value) -> Vec<String> {
    let Some(map) = doc.as_object() else { return vec![] };
    let mut out = token_issues(map).warnings;
    out.extend(layout_warnings(map.get("nodes")));
    out.extend(missing_token_refs(map));
    out.extend(crate::code::code_warnings(map));
    out.extend(crate::check::layer::lint_warnings(doc));
    out
}

/// The result of reading a design file: the migrated document when it is valid, else the errors.
pub struct Parsed {
    pub doc: Option<Value>,
    pub errors: Vec<String>,
}

/// Parses JSON as JavaScript's `JSON.parse` would, without a nesting limit.
pub fn parse_json(text: &str) -> Result<Value, String> {
    use serde::Deserialize;
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let value = Value::deserialize(&mut de).map_err(|e| e.to_string())?;
    de.end().map_err(|e| e.to_string())?;
    Ok(value)
}

pub fn parse_doc(text: &str) -> Parsed {
    match parse_json(text) {
        Err(e) => Parsed { doc: None, errors: vec![format!("JSON 파싱 실패: {e}")] },
        Ok(raw) => {
            let doc = migrate(raw);
            let errors = validate_doc(&doc);
            if errors.is_empty() {
                Parsed { doc: Some(doc), errors }
            } else {
                Parsed { doc: None, errors }
            }
        }
    }
}
