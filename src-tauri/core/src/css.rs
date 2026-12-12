//! Layout-aware CSS for a layer, as the canvas, preview, and export all compute it, and the helpers
//! that turn it into declarations. A CSS map keeps insertion order like a JavaScript object.

use serde_json::{json, Map, Value};

use crate::js;
use crate::layout::stack_css;
use crate::media::is_media;

pub type Css = Map<String, Value>;

/// A property whose JavaScript value is `undefined` (a missing layout or size field). The editor's
/// code wrote such values out as the text "undefined"; keeping that text keeps exports identical.
pub fn undefined() -> Value {
    Value::String("undefined".into())
}

fn field(node: &Map<String, Value>, key: &str) -> Value {
    node.get(key).cloned().unwrap_or_else(undefined)
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

/// CSS for `node` inside `parent`; `site` is the exported page (fixed pins to the window).
pub fn node_css(node: &Map<String, Value>, parent: Option<&Map<String, Value>>, site: bool) -> Css {
    let mut css = node.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
    css.insert("boxSizing".into(), json!("border-box"));
    let pos = node.get("position");
    let pos_is = |name: &str| pos.is_some_and(|p| p == name);
    let parent_layout = parent.and_then(|p| p.get("layout"));
    // Absolute and fixed layers leave the stack they are in.
    let in_flow = js::truthy(parent_layout) && !pos_is("absolute") && !pos_is("fixed");
    let direction = parent_layout.and_then(|l| l.get("direction"));
    let row = direction.is_some_and(|d| d == "row");
    let grid = direction.is_some_and(|d| d == "grid");
    let width = js::nullish(node.get("widthMode")).cloned().unwrap_or(json!("fixed"));
    let height = js::nullish(node.get("heightMode")).cloned().unwrap_or(json!("fixed"));
    let empty = Map::new();
    let pin = node.get("pin").and_then(Value::as_object).unwrap_or(&empty);
    let pin_at = |side: &str| js::finite(pin.get(side));

    // The canvas is one transformed layer, where fixed would act like absolute anyway; only the site pins to the window.
    let position = if pos_is("fixed") {
        json!(if site { "fixed" } else { "absolute" })
    } else {
        js::nullish(pos).cloned().unwrap_or(json!(if in_flow { "relative" } else { "absolute" }))
    };
    css.insert("position".into(), position);
    if !in_flow {
        if pin_at("right").is_some() && pin_at("left").is_none() {
            css.insert("right".into(), pin["right"].clone());
        } else {
            css.insert("left".into(), if pin_at("left").is_some() { pin["left"].clone() } else { field(node, "x") });
        }
        if pin_at("bottom").is_some() && pin_at("top").is_none() {
            css.insert("bottom".into(), pin["bottom"].clone());
        } else {
            css.insert("top".into(), if pin_at("top").is_some() { pin["top"].clone() } else { field(node, "y") });
        }
    } else if pos_is("sticky") {
        for side in SIDES {
            if pin_at(side).is_some() {
                css.insert(side.into(), pin[side].clone());
            }
        }
        if !pin.values().any(|v| js::finite(Some(v)).is_some()) {
            css.insert("top".into(), json!(0));
        }
    }
    if (pos_is("sticky") || pos_is("fixed")) && !css.contains_key("zIndex") {
        css.insert("zIndex".into(), json!(10));
    }
    css.insert("width".into(), if width == "hug" { json!("max-content") } else { field(node, "width") });
    css.insert("height".into(), if height == "hug" { json!("auto") } else { field(node, "height") });
    if in_flow {
        css.insert("flexShrink".into(), json!(0));
        if width == "fill" {
            // A grid child fills its column.
            let fill = if grid {
                json!({ "width": "100%", "minWidth": 0 })
            } else if row {
                json!({ "flex": "1 1 0", "width": "auto", "minWidth": 0 })
            } else {
                json!({ "alignSelf": "stretch", "width": "auto" })
            };
            assign(&mut css, fill);
        }
        if height == "fill" {
            assign(
                &mut css,
                if row { json!({ "alignSelf": "stretch", "height": "auto" }) } else { json!({ "flex": "1 1 0", "height": "auto", "minHeight": 0 }) },
            );
        }
    }
    if js::truthy(node.get("layout")) {
        // Gap and padding bound to a design value in `style` win over the stack's numbers.
        stack_css(&mut css, node);
    }
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind == "ellipse" {
        css.insert("borderRadius".into(), json!("50%"));
    }
    if kind == "text" {
        css.insert("whiteSpace".into(), json!(if width == "hug" { "pre" } else { "pre-wrap" }));
    }
    if kind == "image" || is_media(kind) {
        css.insert("overflow".into(), json!("hidden"));
    }
    if js::truthy(node.get("hidden")) {
        css.insert("display".into(), json!("none"));
    }
    css
}

/// `Object.assign(css, values)`.
fn assign(css: &mut Css, values: Value) {
    if let Value::Object(map) = values {
        for (k, v) in map {
            css.insert(k, v);
        }
    }
}

/// A page frame becomes the document body's content: it fills the window instead of sitting on a canvas.
pub fn page_css(page: &Map<String, Value>) -> Css {
    let mut css = node_css(page, None, false);
    css.shift_remove("left");
    css.shift_remove("top");
    css.insert("position".into(), json!("relative"));
    let hug = page.get("heightMode").is_some_and(|m| m == "hug");
    css.insert("minHeight".into(), if hug { json!(0) } else { field(page, "height") });
    css.insert("height".into(), json!("auto"));
    if js::truthy(page.get("layout")) {
        css.insert("width".into(), json!("100%"));
    } else {
        css.insert("margin".into(), json!("0 auto"));
    }
    css
}

/// An overlay frame sits in the middle of its backdrop instead of at its canvas position.
pub fn overlay_css(node: &Map<String, Value>) -> Css {
    let mut css = node_css(node, None, true);
    css.shift_remove("left");
    css.shift_remove("top");
    css.insert("position".into(), json!("relative"));
    css.insert("maxWidth".into(), json!("100%"));
    css
}

const UNITLESS: [&str; 8] = ["opacity", "fontWeight", "lineHeight", "zIndex", "flex", "flexGrow", "flexShrink", "order"];

fn kebab(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// No characters that could end a declaration or a rule.
pub fn strip_css(s: &str) -> String {
    s.chars().filter(|c| !";{}<>".contains(*c)).collect()
}

fn css_value(key: &str, value: &Value) -> String {
    let text = match value {
        Value::Number(n) if !UNITLESS.contains(&key) => format!("{}px", js::num(n.as_f64().unwrap_or(f64::NAN))),
        v => js::string(Some(v)),
    };
    strip_css(&text)
}

/// Declarations as kebab-case property → value; keys that are not plain words are skipped.
pub fn declarations(css: &Css) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, value) in js::entries(css) {
        if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic()) {
            let name = kebab(key);
            let value = css_value(key, value);
            match out.iter_mut().find(|(k, _)| *k == name) {
                Some(slot) => slot.1 = value,
                None => out.push((name, value)),
            }
        }
    }
    out
}

pub fn block(decls: &[(String, String)]) -> String {
    decls.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";")
}

/// Declarations that turn `base` into `alt`; properties `alt` lacks go back to the browser default.
/// The reverts come first, so reverting a shorthand never undoes the longhands that replace it.
pub fn delta(base: &[(String, String)], alt: &[(String, String)]) -> String {
    let get = |list: &[(String, String)], k: &str| list.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mut out: Vec<String> = base.iter().filter(|(k, _)| get(alt, k).is_none()).map(|(k, _)| format!("{k}:revert")).collect();
    out.extend(alt.iter().filter(|(k, v)| get(base, k).as_ref() != Some(v)).map(|(k, v)| format!("{k}:{v}")));
    out.join(";")
}
