//! The token palette: a frame on the canvas that shows every design value (token), made from the
//! document's `tokens`. Colors are swatches bound to their token, so they follow the theme; numbers
//! are bars or corners of that size; strings show a sample in that font. Making it again replaces
//! the frame, so it stays in step with the tokens.

use serde_json::{json, Map, Value};

use super::{free_spot, GENERATED};
use crate::doc::canvas_pages;
use crate::js;

pub const PALETTE_ID: &str = "token-palette";

pub const INK: &str = "#111827";
pub const MUTED: &str = "#6b7280";
pub const LINE: &str = "#e5e7eb";
pub const PAPER: &str = "#ffffff";

/// A text layer that hugs its copy.
pub fn text(id: String, name: &str, copy: &str, size: f64, weight: u32, color: &str) -> Value {
    let lines = copy.lines().count().max(1) as f64;
    let longest = copy.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
    json!({ "id": id, "type": "text", "name": name, "x": 0, "y": 0, "width": (longest * size * 0.6).ceil().max(8.0), "height": (lines * size * 1.4).ceil(),
        "widthMode": "hug", "heightMode": "hug", "text": copy, "style": { "fontSize": size, "fontWeight": weight, "color": color, "lineHeight": 1.4 } })
}

/// A stack frame; `direction` is row, column, or grid.
pub fn stack(id: String, name: &str, direction: &str, gap: f64, padding: f64, children: Vec<Value>) -> Map<String, Value> {
    let mut f = Map::new();
    for (k, v) in
        [("id", json!(id)), ("type", json!("frame")), ("name", json!(name)), ("x", json!(0)), ("y", json!(0)), ("width", json!(100)), ("height", json!(40))]
    {
        f.insert(k.into(), v);
    }
    f.insert("widthMode".into(), json!("fill"));
    f.insert("heightMode".into(), json!("hug"));
    f.insert("layout".into(), json!({ "direction": direction, "gap": gap, "padding": padding, "align": "start", "justify": "start" }));
    f.insert("children".into(), Value::Array(children));
    f
}

/// The generated top-level frame: a column with a title, a note on how it was made, and sections.
pub fn sheet_frame(id: &str, kind: &str, name: &str, page: &str, at: (f64, f64), width: f64, children: Vec<Value>) -> Value {
    let mut f = stack(id.to_string(), name, "column", 32.0, 48.0, children);
    f.insert(GENERATED.into(), json!(kind));
    if !page.is_empty() {
        f.insert("page".into(), json!(page));
    }
    f.insert("x".into(), json!(at.0));
    f.insert("y".into(), json!(at.1));
    f.insert("width".into(), json!(width));
    f.insert("height".into(), json!(0));
    f.shift_remove("widthMode");
    f.insert("style".into(), json!({ "background": PAPER, "borderRadius": 24, "border": format!("1px solid {LINE}") }));
    let mut frame = Value::Object(f);
    // The frame hugs its content; store about the height the canvas draws, not a placeholder.
    frame["height"] = json!(hug_height(&frame).ceil());
    frame
}

/// About how tall a stack that hugs its content draws: its padding, its children in a column, row,
/// or grid, and the gaps between them. Text heights are the estimates `text` stores.
pub fn hug_height(node: &Value) -> f64 {
    let own = js::finite(node.get("height")).unwrap_or(0.0);
    let Some(layout) = node.get("layout").filter(|_| node.get("heightMode").is_some_and(|m| m == "hug")) else { return own };
    let kids: Vec<f64> = node.get("children").and_then(Value::as_array).into_iter().flatten().map(hug_height).collect();
    let n = |k: &str| js::finite(layout.get(k)).unwrap_or(0.0);
    let gap = n("gap");
    let row_gap = js::finite(layout.get("rowGap")).unwrap_or(gap);
    let padding = n("padding") * 2.0;
    if kids.is_empty() {
        return padding;
    }
    let between = |g: f64, count: usize| g * (count.saturating_sub(1)) as f64;
    let content = match layout.get("direction").and_then(Value::as_str) {
        Some("row") => kids.iter().copied().fold(0.0, f64::max),
        Some("grid") => {
            let columns = js::finite(layout.get("columns")).unwrap_or(3.0).max(1.0) as usize;
            let rows: Vec<f64> = kids.chunks(columns).map(|r| r.iter().copied().fold(0.0, f64::max)).collect();
            rows.iter().sum::<f64>() + between(row_gap, rows.len())
        }
        _ => kids.iter().sum::<f64>() + between(gap, kids.len()),
    };
    padding + content
}

/// A section: a heading and its content.
pub fn section(id: String, title: &str, body: Vec<Value>) -> Value {
    let mut children = vec![text(format!("{id}-title"), "Section title", title, 20.0, 700, INK)];
    children.extend(body);
    Value::Object(stack(id, title, "column", 16.0, 0.0, children))
}

fn token_value(t: &Value, k: &str) -> String {
    match t.get(k) {
        Some(Value::Number(n)) => format!("{}px", js::num(n.as_f64().unwrap_or(0.0))),
        Some(v) => js::string(Some(v)),
        None => String::new(),
    }
}

fn is_radius(t: &Value) -> bool {
    let use_ = js::string(t.get("use")).to_lowercase();
    let words = format!("{} {}", js::string(t.get("id")), js::string(t.get("name"))).to_lowercase();
    use_.contains("radius") || ["radius", "corner", "round", "모서리"].iter().any(|w| words.contains(w))
}

fn is_font(t: &Value) -> bool {
    let words = format!("{} {}", js::string(t.get("id")), js::string(t.get("name"))).to_lowercase();
    ["font", "family", "typeface", "글꼴", "서체"].iter().any(|w| words.contains(w))
}

/// Makes the palette frame for the document's tokens on `page` (default the first canvas page).
/// Returns the frame and whether it replaces one already on the canvas.
pub fn make(doc: &Value, page: Option<&str>) -> Result<(Value, bool), String> {
    let tokens: Vec<&Value> = doc.get("tokens").and_then(Value::as_array).map(|t| t.iter().filter(|t| t.is_object()).collect()).unwrap_or_default();
    if tokens.is_empty() {
        return Err("문서에 토큰이 없습니다. 먼저 디자인 값(tokens)을 만드세요".into());
    }
    let pages = canvas_pages(doc);
    let page = match page.filter(|p| !p.is_empty()) {
        Some(p) if pages.iter().any(|(id, _)| id == p) => p.to_string(),
        Some(p) => return Err(format!("캔버스 페이지 \"{p}\"을 찾을 수 없습니다")),
        None => pages.first().map(|p| p.0.clone()).unwrap_or_default(),
    };
    let existing = doc.get("nodes").and_then(Value::as_array).into_iter().flatten().find(|n| n.get("id").is_some_and(|x| x == PALETTE_ID));
    let at = match existing {
        Some(n) => (js::finite(n.get("x")).unwrap_or(0.0), js::finite(n.get("y")).unwrap_or(0.0)),
        None => free_spot(doc, &page),
    };
    let page = existing.and_then(|n| n.get("page")).and_then(Value::as_str).map(str::to_string).unwrap_or(page);
    let id = |s: &str| format!("{PALETTE_ID}-{s}");
    let tid = |t: &Value| js::string(t.get("id"));
    let empty = Map::new();
    let all = crate::modes::collections(doc.as_object().unwrap_or(&empty));
    // The first mode's value, then every other mode that has its own (`#fff · 다크 #111`).
    let shown_values = |t: &Value| -> String {
        let mut out = token_value(t, "value");
        let Some(map) = t.as_object() else { return out };
        if let Some(c) = all.iter().find(|c| c.id == crate::modes::collection_of(map)) {
            for m in c.modes.iter().skip(1).filter(|m| crate::modes::has_value(map, m)) {
                let v = crate::modes::value_in(map, m).cloned();
                out.push_str(&format!(" · {} {}", crate::modes::mode_label(m), token_value(&json!({ "v": v }), "v")));
            }
        }
        out
    };
    let mut sections = Vec::new();

    let colors: Vec<&&Value> = tokens.iter().filter(|t| t.get("kind").is_some_and(|k| k == "color")).collect();
    if !colors.is_empty() {
        let cards = colors
            .iter()
            .map(|t| {
                let i = tid(t);
                let swatch = json!({ "id": id(&format!("{i}-swatch")), "type": "rectangle", "name": "Swatch", "x": 0, "y": 0, "width": 200, "height": 72, "widthMode": "fill",
                    "style": { "background": format!("var(--token-{i})"), "borderRadius": 12, "border": format!("1px solid {LINE}") } });
                let value = shown_values(t);
                let mut card = stack(id(&format!("{i}-card")), &js::string(t.get("name")), "column", 6.0, 0.0, vec![
                    swatch,
                    text(id(&format!("{i}-name")), "Name", &js::string(t.get("name")), 14.0, 700, INK),
                    text(id(&format!("{i}-id")), "Id", &format!("--token-{i}"), 12.0, 400, MUTED),
                    text(id(&format!("{i}-value")), "Value", &value, 12.0, 400, MUTED),
                ]);
                card.insert("width".into(), json!(200));
                Value::Object(card)
            })
            .collect();
        let mut grid = stack(id("colors-grid"), "Swatches", "grid", 20.0, 0.0, cards);
        grid["layout"]["columns"] = json!(4);
        grid["layout"]["rowGap"] = json!(28);
        sections.push(section(id("colors"), &format!("색 {}개", colors.len()), vec![Value::Object(grid)]));
    }

    let numbers: Vec<&&Value> = tokens.iter().filter(|t| t.get("kind").is_some_and(|k| k == "number")).collect();
    if !numbers.is_empty() {
        let rows = numbers
            .iter()
            .map(|t| {
                let i = tid(t);
                let n = js::finite(t.get("value"))
                    .or_else(|| t.get("value").and_then(Value::as_str).map(js::number_from_str).filter(|n| n.is_finite()))
                    .unwrap_or(0.0);
                let shape = if is_radius(t) {
                    json!({ "id": id(&format!("{i}-shape")), "type": "rectangle", "name": "Corner", "x": 0, "y": 0, "width": 56, "height": 56,
                        "style": { "background": "#eef2ff", "border": "2px solid #6366f1", "borderRadius": format!("var(--token-{i})") } })
                } else {
                    json!({ "id": id(&format!("{i}-shape")), "type": "rectangle", "name": "Size", "x": 0, "y": 0, "width": n.clamp(1.0, 480.0), "height": 16,
                        "style": { "background": "#6366f1", "borderRadius": 4 } })
                };
                let mut label = text(
                    id(&format!("{i}-name")),
                    "Name",
                    &format!("{} · --token-{i} · {}", js::string(t.get("name")), token_value(t, "value")),
                    14.0,
                    400,
                    INK,
                );
                label["width"] = json!(320);
                label["widthMode"] = json!("fixed");
                let mut row = stack(id(&format!("{i}-row")), &js::string(t.get("name")), "row", 16.0, 0.0, vec![label, shape]);
                row["layout"]["align"] = json!("center");
                Value::Object(row)
            })
            .collect();
        sections.push(section(id("numbers"), &format!("숫자 {}개", numbers.len()), rows));
    }

    let strings: Vec<&&Value> = tokens.iter().filter(|t| t.get("kind").is_some_and(|k| k == "string")).collect();
    if !strings.is_empty() {
        let rows = strings
            .iter()
            .map(|t| {
                let i = tid(t);
                let copy = if is_font(t) { "가나다 Aa 123".to_string() } else { token_value(t, "value") };
                let mut sample = text(id(&format!("{i}-sample")), "Sample", &copy, 20.0, 400, INK);
                if is_font(t) {
                    sample["style"]["fontFamily"] = json!(format!("var(--token-{i})"));
                }
                Value::Object(stack(
                    id(&format!("{i}-row")),
                    &js::string(t.get("name")),
                    "column",
                    4.0,
                    0.0,
                    vec![
                        text(
                            id(&format!("{i}-name")),
                            "Name",
                            &format!("{} · --token-{i} · {}", js::string(t.get("name")), token_value(t, "value")),
                            13.0,
                            400,
                            MUTED,
                        ),
                        sample,
                    ],
                ))
            })
            .collect();
        sections.push(section(id("strings"), &format!("문자 {}개", strings.len()), rows));
    }

    let mut children = vec![
        text(id("title"), "Title", "디자인 값", 32.0, 700, INK),
        text(id("about"), "About", &format!("토큰 {}개에서 만든 프레임이에요. 토큰을 바꾸면 다시 만들어 맞추세요.", tokens.len()), 14.0, 400, MUTED),
    ];
    children.extend(sections);
    Ok((sheet_frame(PALETTE_ID, "token-palette", "Token palette", &page, at, 1040.0, children), existing.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_a_valid_generated_frame() {
        let mut doc = json!({ "version": 2, "tokens": [
            { "id": "brand", "name": "Brand", "kind": "color", "value": "#3355ff", "dark": "#99aaff" },
            { "id": "radius-md", "name": "Radius M", "kind": "number", "value": 12 },
            { "id": "space-4", "name": "Space 16", "kind": "number", "value": 16 },
            { "id": "font-body", "name": "Body font", "kind": "string", "value": "Pretendard" }
        ], "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 400, "height": 300 }] });
        let (frame, replaced) = make(&doc, None).unwrap();
        assert!(!replaced);
        assert_eq!(frame["x"], json!(600.0));
        assert_eq!(frame["generated"], json!("token-palette"));
        super::super::place_generated(&mut doc, frame);
        let parsed = crate::parse_doc(&js::file_text(&doc));
        assert!(parsed.doc.is_some(), "{:?}", parsed.errors);
        let text = js::stringify(&doc, 0);
        assert!(text.contains("\"borderRadius\":\"var(--token-radius-md)\""));
        assert!(text.contains("\"fontFamily\":\"var(--token-font-body)\""));
        assert!(text.contains("#3355ff · 다크 #99aaff"));
        // Making it again replaces it in place.
        let (_, again) = make(&doc, None).unwrap();
        assert!(again);
        assert!(!crate::export_html(&doc, None).contains("디자인 값"), "not a site page");
    }
}
