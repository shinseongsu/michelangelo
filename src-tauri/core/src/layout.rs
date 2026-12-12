//! Auto layout stacks: a `row` or `column` flex stack (optionally wrapping) or a `grid` of equal
//! columns. `rowGap` and the per-side paddings override the shared `gap` and `padding`.

use serde_json::{json, Map, Value};

use crate::css::{self, Css};
use crate::js;
use crate::tokens::token_ref;
use crate::Issues;

pub const SIDES: [&str; 4] = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];
pub const SPACING_KEYS: [&str; 7] = ["gap", "padding", "rowGap", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];
pub const MAX_GRID_COLUMNS: f64 = 100.0;
const DEFAULT_COLUMNS: f64 = 3.0;

fn flex_align(v: Option<&Value>) -> Value {
    match js::nullish(v).map_or(Some("start"), Value::as_str) {
        Some("start") => json!("flex-start"),
        Some("center") => json!("center"),
        Some("end") => json!("flex-end"),
        Some("between") => json!("space-between"),
        _ => css::undefined(),
    }
}

/// A layout field as JavaScript reads it: a missing field is `undefined`.
fn field(layout: &Map<String, Value>, key: &str) -> Value {
    layout.get(key).cloned().unwrap_or_else(css::undefined)
}

/// CSS for a stack without per-side or design value spacing: what `stack_css` starts from.
fn layout_css(layout: &Map<String, Value>) -> Css {
    let grid = layout.get("direction").is_some_and(|d| d == "grid");
    let mut out = Css::new();
    out.insert("display".into(), json!(if grid { "grid" } else { "flex" }));
    if grid {
        let columns = if js::is_integer(layout.get("columns")) { js::finite(layout.get("columns")).unwrap_or(DEFAULT_COLUMNS) } else { DEFAULT_COLUMNS };
        out.insert("gridTemplateColumns".into(), json!(format!("repeat({}, minmax(0, 1fr))", js::num(columns))));
    } else {
        out.insert("flexDirection".into(), field(layout, "direction"));
        // Only an explicit `wrap` sets flex-wrap, so an older `style.flexWrap` keeps working.
        if layout.contains_key("wrap") {
            out.insert("flexWrap".into(), json!(if js::truthy(layout.get("wrap")) { "wrap" } else { "nowrap" }));
        }
    }
    out.insert("gap".into(), field(layout, "gap"));
    out.insert("padding".into(), field(layout, "padding"));
    out.insert("alignItems".into(), flex_align(layout.get("align")));
    out.insert("justifyContent".into(), flex_align(layout.get("justify")));
    out
}

/// A spacing value bound to a design value in `style`, such as "var(--token-space)".
fn bound(node: &Map<String, Value>, key: &str) -> Option<Value> {
    let value = node.get("style").and_then(|s| s.get(key));
    token_ref(value).and(value.cloned())
}

/// Adds a stack's CSS to `out` (which starts as the node's `style`). Spacing bound to a design value
/// in `style` wins over the layout's numbers. With `rowGap` or a per-side padding, the shorthand is
/// written out as longhands, so no shorthand comes after a longhand and undoes it.
pub fn stack_css(out: &mut Css, node: &Map<String, Value>) {
    let empty = Map::new();
    let layout = node.get("layout").and_then(Value::as_object).unwrap_or(&empty);
    for (k, v) in layout_css(layout) {
        out.insert(k, v);
    }
    let gap = bound(node, "gap").unwrap_or_else(|| field(layout, "gap"));
    let padding = bound(node, "padding").unwrap_or_else(|| field(layout, "padding"));
    out.insert("gap".into(), gap.clone());
    out.insert("padding".into(), padding.clone());
    let put = |out: &mut Css, key: &str, value: Value| {
        out.shift_remove(key);
        out.insert(key.into(), value);
    };
    if let Some(row_gap) = bound(node, "rowGap").or_else(|| layout.get("rowGap").cloned()) {
        out.shift_remove("gap");
        put(out, "rowGap", row_gap);
        put(out, "columnGap", gap);
    }
    let sides: Vec<Option<Value>> = SIDES.iter().map(|side| bound(node, side).or_else(|| layout.get(*side).cloned())).collect();
    if sides.iter().any(Option::is_some) {
        out.shift_remove("padding");
        for (side, value) in SIDES.iter().zip(sides) {
            put(out, side, value.filter(|v| !v.is_null()).unwrap_or_else(|| padding.clone()));
        }
    }
}

/// Problems with a node's `layout`; `at` is the node's JSON path.
pub fn layout_issues(node: &Map<String, Value>, where_: &str) -> Issues {
    let mut out = Issues::default();
    let layout = match node.get("layout") {
        None | Some(Value::Null) => return out,
        Some(v) => v,
    };
    let at = format!("{where_}.layout");
    let Some(layout) = layout.as_object() else {
        out.errors.push(format!(
            "{at}: 객체여야 합니다 (예: {{ \"direction\": \"column\", \"gap\": 16, \"padding\": 16, \"align\": \"start\", \"justify\": \"start\" }})"
        ));
        return out;
    };
    if !layout.get("direction").and_then(Value::as_str).is_some_and(|d| ["row", "column", "grid"].contains(&d)) {
        out.errors.push(format!("{at}.direction: row, column, grid 중 하나여야 합니다 (예: \"column\")"));
    }
    for key in SPACING_KEYS {
        let value = layout.get(key);
        let required = key == "gap" || key == "padding";
        if value.is_none() && !required {
            continue;
        }
        if js::finite(value).is_some_and(|n| n >= 0.0) {
            continue;
        }
        let fix = if token_ref(value).is_some() {
            format!("디자인 값은 layout이 아니라 style.{key}에 \"{}\"로 쓰고, layout.{key}에는 숫자를 두세요", js::string(value))
        } else {
            "단위 없이 숫자만 쓰세요 (예: 16 → 16px)".to_string()
        };
        let missing = if value.is_none() { "필요합니다. " } else { "" };
        out.errors.push(format!("{at}.{key}: {missing}0 이상의 숫자여야 합니다. {fix}"));
    }
    if let Some(columns) = layout.get("columns") {
        let n = js::finite(Some(columns));
        if !js::is_integer(Some(columns)) || n.is_some_and(|n| !(1.0..=MAX_GRID_COLUMNS).contains(&n)) {
            out.errors.push(format!("{at}.columns: 1–100 사이 정수여야 합니다 (예: 3)"));
        }
    }
    if let Some(wrap) = layout.get("wrap") {
        if !wrap.is_boolean() {
            out.warnings.push(format!("{at}.wrap: true 또는 false로 쓰세요 (지금 값 {})", js::stringify(wrap, 0)));
        }
    }
    out
}

/// Layout warnings for every node in the document; errors are reported by validation.
pub fn layout_warnings(nodes: Option<&Value>) -> Vec<String> {
    fn walk(list: Option<&Value>, path: &str, out: &mut Vec<String>) {
        let Some(list) = list.and_then(Value::as_array) else { return };
        for (i, n) in list.iter().enumerate() {
            let Some(n) = n.as_object() else { continue };
            let at = format!("{path}[{i}]");
            out.extend(layout_issues(n, &at).warnings);
            walk(n.get("children"), &format!("{at}.children"), out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, "nodes", &mut out);
    out
}
