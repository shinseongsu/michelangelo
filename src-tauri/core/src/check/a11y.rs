//! 접근성 점검 on the document as the canvas shows it (instances expanded): WCAG 2.x text contrast
//! in each theme, the size of what can be pressed, image `alt`, and pressed/disabled variants of
//! button components. Larger fonts breaking layout need the rendered canvas; the editor's 문구 점검
//! measures that, and its panel shows those results next to these.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::color::{self, Rgba, BLACK, WHITE};
use super::walk::{spots, Loc};
use super::{display_name, short, Config, Finding, Fix, Report, Severity};
use crate::doc::canvas_pages;
use crate::js;
use crate::modes;
use crate::resolve::{expand, SEP};

const MEDIA: [&str; 4] = ["image", "video", "lottie", "rive"];

/// Token values for one theme (one combination of color modes), ready to replace `var(--token-<id>)`.
struct Theme {
    name: String,
    vars: HashMap<String, String>,
}

/// Contrast is checked in every combination of the modes of collections with color tokens.
const MAX_THEMES: usize = 32;

fn themes(doc: &Value) -> Vec<Theme> {
    let empty = Map::new();
    let map = doc.as_object().unwrap_or(&empty);
    let mut out = themes_of(&modes::applied(map));
    let all = modes::collections(map);
    let shown = modes::shown_extensions(map);
    let name_of = |id: &str| all.iter().find(|c| c.id == id).map_or(id.to_string(), |c| c.name.clone());
    if let Some((_, e)) = shown.first() {
        for t in &mut out {
            t.name = format!("{} · {}", name_of(e), t.name);
        }
    }
    // Each extension of a collection with color tokens (a brand that changes them) is checked too.
    // With an extension shown, the collection without it is checked too.
    for (root, _) in &shown {
        for mut t in themes_of(&modes::with_extension(map, root, None)) {
            t.name = format!("기본 · {}", t.name);
            out.push(t);
        }
    }
    for ext in all.iter().filter(|c| c.extends.is_some()) {
        let root = modes::root_of(&all, &ext.id);
        let has_color = map
            .get("tokens")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .any(|t| t.get("kind").is_some_and(|k| k == "color") && modes::collection_of(t) == root);
        if !has_color || shown.iter().any(|(_, e)| *e == ext.id) || out.len() >= MAX_THEMES {
            continue;
        }
        for mut t in themes_of(&modes::with_extension(map, &root, Some(&ext.id))) {
            t.name = format!("{} · {}", name_of(&ext.id), t.name);
            out.push(t);
        }
    }
    out.truncate(MAX_THEMES);
    out
}

fn themes_of(map: &Map<String, Value>) -> Vec<Theme> {
    let list: Vec<&Map<String, Value>> = map.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    let vars = |chosen: &HashMap<String, String>| -> HashMap<String, String> {
        list.iter().map(|t| (js::string(t.get("id")), format!("{}{}", js::string(modes::value_with(t, chosen)), crate::tokens::unit_of(t)))).collect()
    };
    if modes::uses_modes(map) {
        let mut ids: Vec<String> = Vec::new();
        for t in list.iter().filter(|t| t.get("kind").is_some_and(|k| k == "color")) {
            let c = modes::collection_of(t).to_string();
            if !ids.contains(&c) {
                ids.push(c);
            }
        }
        return modes::combinations(map, &ids, MAX_THEMES).into_iter().map(|(name, chosen)| Theme { vars: vars(&chosen), name }).collect();
    }
    let has_dark = list.iter().any(|t| js::truthy(t.get("dark")));
    let make = |name: &str, dark: bool| {
        let mut chosen = HashMap::new();
        chosen.insert(modes::COLOR.to_string(), if dark { "dark" } else { "light" }.to_string());
        Theme { name: name.into(), vars: vars(&chosen) }
    };
    if has_dark {
        vec![make("light", false), make("dark", true)]
    } else {
        vec![make(if map.get("theme").is_some_and(|t| t == "dark") { "dark" } else { "light" }, false)]
    }
}

impl Theme {
    /// The value with each token binding replaced by the token's value in this theme.
    fn resolve(&self, s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find("var(--token-") {
            out.push_str(&rest[..i]);
            let after = &rest[i + "var(--token-".len()..];
            let Some(close) = after.find(')') else {
                out.push_str(&rest[i..]);
                return out;
            };
            let inner = &after[..close];
            let (id, fallback) = inner.split_once(',').map_or((inner, None), |(a, b)| (a, Some(b.trim())));
            out.push_str(self.vars.get(id.trim()).map(String::as_str).or(fallback).unwrap_or(""));
            rest = &after[close + 1..];
        }
        out.push_str(rest);
        out
    }

    fn label(&self) -> String {
        self.name.split(" · ").map(modes::mode_label).collect::<Vec<_>>().join(" · ")
    }
}

/// What lies under a layer: a known opaque color, or something the check cannot read (an image, a gradient).
#[derive(Clone, Copy)]
enum Under {
    Color(Rgba),
    Unknown,
}

fn style_str<'a>(node: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    node.get("style").and_then(|s| s.get(k)).and_then(Value::as_str)
}

fn num(node: &Map<String, Value>, k: &str) -> f64 {
    js::finite(node.get(k)).unwrap_or(0.0)
}

fn opacity(node: &Map<String, Value>) -> f64 {
    let v = node.get("style").and_then(|s| s.get("opacity"));
    v.and_then(Value::as_f64).or_else(|| v.and_then(Value::as_str).and_then(|s| s.trim().parse().ok())).unwrap_or(1.0).clamp(0.0, 1.0)
}

/// The layer's own background laid over `under`.
fn paint(node: &Map<String, Value>, under: Under, theme: &Theme, alpha: f64) -> Under {
    if MEDIA.contains(&node.get("type").and_then(Value::as_str).unwrap_or_default()) {
        return Under::Unknown;
    }
    let Some(bg) = style_str(node, "background").or_else(|| style_str(node, "backgroundColor")) else { return under };
    let bg = theme.resolve(bg);
    if bg.contains("gradient(") || bg.contains("url(") {
        return Under::Unknown;
    }
    match (color::parse(&bg), under) {
        (Some(c), Under::Color(u)) => Under::Color(c.over(&u, alpha)),
        (Some(c), Under::Unknown) if c.a * alpha >= 0.99 => Under::Color(c.over(&WHITE, 1.0)),
        _ => under,
    }
}

fn hidden(node: &Map<String, Value>) -> bool {
    node.get("hidden").is_some_and(|h| h == true) || style_str(node, "display") == Some("none")
}

fn contains(outer: &Map<String, Value>, inner: &Map<String, Value>) -> bool {
    let (ox, oy, ow, oh) = (num(outer, "x"), num(outer, "y"), num(outer, "width"), num(outer, "height"));
    let (ix, iy, iw, ih) = (num(inner, "x"), num(inner, "y"), num(inner, "width"), num(inner, "height"));
    ox <= ix && oy <= iy && ox + ow >= ix + iw && oy + oh >= iy + ih
}

fn overlaps(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    let (ax, ay, aw, ah) = (num(a, "x"), num(a, "y"), num(a, "width"), num(a, "height"));
    let (bx, by, bw, bh) = (num(b, "x"), num(b, "y"), num(b, "width"), num(b, "height"));
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

fn is_large(node: &Map<String, Value>) -> bool {
    let style = node.get("style");
    let size = style.and_then(|s| s.get("fontSize")).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim_end_matches("px").parse().ok())));
    let size = size.unwrap_or(16.0);
    let weight = style.and_then(|s| s.get("fontWeight"));
    let bold = weight.and_then(|w| w.as_f64().or_else(|| w.as_str().and_then(|s| if s == "bold" { Some(700.0) } else { s.parse().ok() }))).unwrap_or(400.0);
    size >= 24.0 || (size >= 18.66 && bold >= 700.0)
}

/// A text color that meets `need` on `bg`, found by mixing toward black or white.
fn better(fg: &Rgba, bg: &Rgba, need: f64) -> Option<Rgba> {
    let toward = if bg.luminance() > 0.4 { BLACK } else { WHITE };
    (1..=20).map(|i| Rgba { a: f64::from(i) * 0.05, ..toward }.over(fg, 1.0)).find(|c| color::contrast(c, bg) >= need)
}

struct Walk<'a> {
    config: &'a Config,
    themes: Vec<Theme>,
    mains: HashMap<String, &'a Map<String, Value>>,
    raw: HashMap<String, Loc>,
    findings: Vec<Finding>,
    checked: usize,
    unknown: usize,
    /// Failing text and background colors, with the ratio and how many texts use them.
    pairs: HashMap<(String, String), (f64, usize)>,
}

/// One text's contrast in one theme: (ratio, needed, text color, background).
type Measure = (f64, f64, Rgba, Rgba);

impl Walk<'_> {
    fn loc_of(&self, id: &str) -> Loc {
        let base = id.split(SEP).next().unwrap_or(id);
        self.raw.get(id).or_else(|| self.raw.get(base)).cloned().unwrap_or_default()
    }

    fn pressable(&self, node: &Map<String, Value>) -> bool {
        let taps = |m: &Map<String, Value>| {
            m.get("interactions")
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|i| matches!(i.get("on").and_then(Value::as_str), Some("tap" | "press"))))
        };
        js::truthy(node.get("link"))
            || js::truthy(node.get("press"))
            || style_str(node, "cursor") == Some("pointer")
            || taps(node)
            || node.get("instanceOf").and_then(Value::as_str).and_then(|m| self.mains.get(m)).is_some_and(|m| taps(m))
    }

    /// `unders[t]` is what lies under this layer in theme `t`; `fg[t]` the inherited text color.
    fn node(&mut self, node: &Map<String, Value>, page: &str, unders: &[Under], fg: &[Option<String>], alpha: f64) {
        if hidden(node) {
            return;
        }
        let alpha = alpha * opacity(node);
        let id = js::string(node.get("id"));
        let unders: Vec<Under> = unders.iter().zip(&self.themes).map(|(u, t)| paint(node, *u, t, alpha)).collect();
        let fg: Vec<Option<String>> = fg.iter().map(|f| style_str(node, "color").map(str::to_string).or_else(|| f.clone())).collect();
        if node.get("type").is_some_and(|t| t == "text") && node.get("text").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty()) {
            self.text(node, &id, page, &unders, &fg, alpha);
        }
        if self.pressable(node) {
            self.target(node, &id, page);
            self.name(node, &id, page);
        }
        let children: Vec<&Map<String, Value>> = node.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
        let stack = node.get("layout").is_some_and(Value::is_object);
        for (i, child) in children.iter().enumerate() {
            let mut under = unders.clone();
            // Without a stack, a layer drawn earlier that covers this one is its background.
            if !stack {
                let is_text = child.get("type").is_some_and(|t| t == "text");
                for below in children[..i].iter().filter(|b| !hidden(b) && b.get("type").is_some_and(|t| t != "text")) {
                    if contains(below, child) {
                        under = under.iter().zip(&self.themes).map(|(u, t)| paint(below, *u, t, alpha * opacity(below))).collect();
                    } else if is_text
                        && overlaps(below, child)
                        && (MEDIA.contains(&below.get("type").and_then(Value::as_str).unwrap_or_default()) || style_str(below, "background").is_some())
                    {
                        // Copy partly over a picture or a shape: which part is under the letters is unknown.
                        under = vec![Under::Unknown; under.len()];
                    }
                }
            }
            self.node(child, page, &under, &fg, alpha);
        }
    }

    fn text(&mut self, node: &Map<String, Value>, id: &str, page: &str, unders: &[Under], fg: &[Option<String>], alpha: f64) {
        // Outlined or shadowed text gets its contrast from the outline; leave it to people.
        if style_str(node, "WebkitTextStroke").is_some() || style_str(node, "textShadow").is_some_and(|s| s != "none") {
            self.unknown += 1;
            return;
        }
        let need = if is_large(node) { 3.0 } else { 4.5 };
        let mut measured: Vec<(usize, Measure)> = Vec::new();
        for (i, theme) in self.themes.iter().enumerate() {
            let Under::Color(bg) = unders[i] else {
                self.unknown += 1;
                return;
            };
            let written = fg[i].as_deref().map(|f| theme.resolve(f));
            let Some(text) = written.as_deref().map_or(Some(BLACK), color::parse) else {
                self.unknown += 1;
                return;
            };
            let shown = text.over(&bg, alpha);
            measured.push((i, (color::contrast(&shown, &bg), need, shown, bg)));
        }
        self.checked += 1;
        let failing: Vec<&(usize, Measure)> = measured.iter().filter(|(_, m)| js::round(m.0, 2) < m.1).collect();
        let Some((_, (ratio, need, shown, bg))) = failing.first().copied() else { return };
        let severity = self.config.severity("contrast");
        if severity == Severity::Off {
            return;
        }
        self.pairs.entry((shown.hex(), bg.hex())).or_insert((js::round(*ratio, 2), 0)).1 += 1;
        let which: Vec<String> = failing.iter().map(|(i, _)| self.themes[*i].label()).collect();
        let name = display_name(node, id);
        let size = if *need < 4.5 { "큰 글씨" } else { "글씨" };
        let message = format!(
            "'{name}'의 글자 대비가 {}:1로 {size} 기준 {}:1보다 낮아요 ({} 테마, 글자 {} · 배경 {}).",
            short(*ratio),
            short(*need),
            which.join("·"),
            shown.hex(),
            bg.hex()
        );
        let loc = self.loc_of(id).key("style").key("color");
        let mut f = Finding::new("contrast", severity, id, page, loc.clone(), message);
        f.current = fg[failing[0].0].clone().map(Value::String);
        f.extra.insert("ratio".into(), json!(js::round(*ratio, 2)));
        f.extra.insert("required".into(), json!(need));
        f.extra.insert("themes".into(), json!(failing.iter().map(|(i, _)| self.themes[*i].name.clone()).collect::<Vec<_>>()));
        if let Some(c) = better(shown, bg, *need) {
            f.suggestion = Some(c.hex());
            let literal = style_str(node, "color").is_some_and(|c| !c.contains("var("));
            // With light and dark themes one literal color cannot suit both; the fix is a token per theme.
            if literal && self.themes.len() == 1 && !id.contains(SEP) && self.raw.contains_key(id) {
                f.fix = Some(Fix::set(loc, json!(c.hex())));
            }
        }
        self.findings.push(f);
    }

    fn target(&mut self, node: &Map<String, Value>, id: &str, page: &str) {
        let (w, h) = (num(node, "width"), num(node, "height"));
        let hug = |k: &str| node.get(k).is_some_and(|m| m == "hug");
        // A hugging side is drawn at its content's size, which the file does not store; judge the other side.
        let (side, what) = match (hug("widthMode"), hug("heightMode")) {
            (true, false) | (true, true) => (h, "높이"),
            (false, true) => (w, "너비"),
            (false, false) if w <= h => (w, "너비"),
            (false, false) => (h, "높이"),
        };
        let min = self.config.number("touch-target-min").unwrap_or(24.0);
        let rec = self.config.number("touch-target").unwrap_or(44.0);
        let (rule, limit, word) = if side < min {
            ("touch-target-min", min, "최소")
        } else if side < rec {
            ("touch-target", rec, "권장")
        } else {
            return;
        };
        let severity = self.config.severity(rule);
        if severity == Severity::Off {
            return;
        }
        let name = display_name(node, id);
        let message = format!("'{name}'의 누르는 영역 {what}가 {}px로 {word} {}px보다 작아요.", short(side), short(limit));
        let mut f = Finding::new(rule, severity, id, page, self.loc_of(id), message);
        f.suggestion = Some(format!("{what}를 {}px 이상으로 키우거나 여백(padding)을 넣으세요", short(limit)));
        f.extra.insert("size".into(), json!([js::round(w, 1), js::round(h, 1)]));
        self.findings.push(f);
    }
}

/// Whether a layer gives a screen reader a name: its own `ariaLabel`, visible copy, or an image `alt` inside it.
fn has_name(node: &Map<String, Value>) -> bool {
    if hidden(node) {
        return false;
    }
    let filled = |k: &str| node.get(k).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
    if filled("ariaLabel")
        || (node.get("type").is_some_and(|t| t == "text") && filled("text"))
        || (node.get("type").is_some_and(|t| t == "image") && filled("alt"))
    {
        return true;
    }
    node.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).any(has_name)
}

impl Walk<'_> {
    /// A link or button that shows only an icon (no copy, no image `alt`) needs `ariaLabel`.
    fn name(&mut self, node: &Map<String, Value>, id: &str, page: &str) {
        let severity = self.config.severity("pressable-name");
        if severity == Severity::Off || has_name(node) {
            return;
        }
        let label = display_name(node, id);
        let what = if js::truthy(node.get("link")) { "링크" } else { "버튼" };
        let message = format!("'{label}' {what}에 글자가 없어 화면 읽기 프로그램이 이름을 읽지 못해요. ariaLabel에 무엇을 하는지 적으세요.");
        let loc = self.loc_of(id).key("ariaLabel");
        let mut f = Finding::new("pressable-name", severity, id, page, loc.clone(), message);
        let raw = js::string(node.get("name"));
        if meaningful(&raw, id) {
            f.suggestion = Some(raw.clone());
            if !id.contains(SEP) && self.raw.contains_key(id) {
                f.fix = Some(Fix::set(loc, json!(raw)));
            }
        }
        self.findings.push(f);
    }
}

fn values_match(main: &Map<String, Value>, words: &[&str]) -> bool {
    main.get("props").and_then(Value::as_array).into_iter().flatten().filter(|p| p.get("type").is_some_and(|t| t == "variant")).any(|p| {
        p.get("values").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).any(|v| {
            let v = v.to_lowercase();
            words.iter().any(|w| v.contains(w))
        })
    })
}

/// Generic names that say nothing about a picture.
fn meaningful(name: &str, id: &str) -> bool {
    let n = name.trim().to_lowercase();
    // A file-like slug ("cast2-seokgodae") names the picture for the designer, not for a reader.
    let slug = n.is_ascii() && !n.contains(' ');
    let base = n.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '-' || c == '_');
    !slug && !n.is_empty() && n != id.to_lowercase() && !["image", "img", "이미지", "사진", "picture", "photo", "rectangle", ""].contains(&base)
}

fn raw_checks(doc: &Value, config: &Config, page: Option<&str>, out: &mut Vec<Finding>) {
    for spot in spots(doc, page).iter().filter(|s| !s.is_override && !config.skips(&s.page)) {
        let node = spot.obj;
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        let name = display_name(node, &spot.id);
        if kind == "image" && !node.contains_key("alt") && config.severity("image-alt") != Severity::Off {
            let message = format!("이미지 '{name}'에 대체 텍스트(alt)가 없어요. 무엇을 보여 주는지 적고, 꾸미기용이면 \"alt\": \"\"로 두세요.");
            let mut f = Finding::new("image-alt", config.severity("image-alt"), spot.id.clone(), &spot.page, spot.loc.key("alt"), message);
            let raw_name = js::string(node.get("name"));
            if meaningful(&raw_name, &spot.id) {
                f.suggestion = Some(raw_name.clone());
                f.fix = Some(Fix::set(spot.loc.key("alt"), json!(raw_name)));
            }
            out.push(f);
        }
        if node.get("component").is_some_and(|c| c == true) && config.severity("button-states") != Severity::Off {
            let words = format!("{} {}", js::string(node.get("name")), spot.id).to_lowercase();
            let taps = node
                .get("interactions")
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|i| matches!(i.get("on").and_then(Value::as_str), Some("tap" | "press"))));
            if !(["button", "btn", "버튼", "cta"].iter().any(|w| words.contains(w)) || taps || js::truthy(node.get("link"))) {
                continue;
            }
            let pressed = js::truthy(node.get("press"))
                || node.get("interactions").and_then(Value::as_array).is_some_and(|l| l.iter().any(|i| i.get("on").is_some_and(|o| o == "press")))
                || values_match(node, &["press", "active", "눌림", "누름", "탭"]);
            let disabled = values_match(node, &["disabled", "disable", "inactive", "비활성", "사용 불가"]);
            let mut missing = Vec::new();
            if !pressed {
                missing.push("눌림(Pressed)");
            }
            if !disabled {
                missing.push("비활성(Disabled)");
            }
            if missing.is_empty() {
                continue;
            }
            let message = format!("버튼 컴포넌트 '{name}'에 {} 상태가 없어요. 변형 속성에 값을 더하거나 press 효과를 주세요.", missing.join("·"));
            let severity = if pressed { Severity::Info } else { config.severity("button-states") };
            let mut f = Finding::new("button-states", severity, spot.id.clone(), &spot.page, spot.loc.clone(), message);
            f.extra.insert("missing".into(), json!(missing.iter().map(|m| if m.starts_with('눌') { "pressed" } else { "disabled" }).collect::<Vec<_>>()));
            out.push(f);
        }
    }
}

pub fn check(doc: &Value, config: &Config, page: Option<&str>) -> Report {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let expanded = expand(nodes);
    let pages = canvas_pages(doc);
    let mut mains = HashMap::new();
    for n in nodes.iter().filter_map(Value::as_object).filter(|n| n.get("component").is_some_and(|c| c == true)) {
        mains.insert(js::string(n.get("id")), n);
    }
    let raw = spots(doc, None).into_iter().filter(|s| !s.is_override).map(|s| (s.id, s.loc)).collect();
    let mut walk = Walk { config, themes: themes(doc), mains, raw, findings: Vec::new(), checked: 0, unknown: 0, pairs: HashMap::new() };
    let start: Vec<Under> = walk.themes.iter().map(|_| Under::Color(WHITE)).collect();
    let fg: Vec<Option<String>> = walk.themes.iter().map(|_| None).collect();
    for (top, original) in expanded.iter().zip(nodes) {
        let on = super::walk::page_of(&pages, original);
        if page.is_some_and(|p| p != on) || config.skips(&on) {
            continue;
        }
        if let Some(map) = top.as_object() {
            walk.node(map, &on, &start, &fg, 1.0);
        }
    }
    raw_checks(doc, config, page, &mut walk.findings);
    let scaled = super::large_text::check(doc, &expanded, nodes, &walk.raw, config, page);
    walk.findings.extend(scaled.0);
    let mut report = Report { findings: walk.findings, extra: Map::new() };
    let themes: Vec<&str> = walk.themes.iter().map(|t| t.name.as_str()).collect();
    let mut pairs: Vec<_> = walk.pairs.iter().collect();
    pairs.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then(a.0.cmp(b.0)));
    let pairs: Vec<Value> =
        pairs.into_iter().take(10).map(|((fg, bg), (ratio, n))| json!({ "text": fg, "background": bg, "ratio": ratio, "count": n })).collect();
    if let Some(info) = scaled.1 {
        report.extra.insert("fontScale".into(), info);
    }
    report.extra.insert("contrast".into(), json!({ "checked": walk.checked, "unknown": walk.unknown, "themes": themes, "failingPairs": pairs }));
    report.extra.insert(
        "notes".into(),
        json!([
            "글자 대비는 WCAG 2.x 기준이에요 (보통 글씨 4.5:1, 24px 이상이거나 18.66px 이상 굵은 글씨 3:1).",
            "unknown은 이미지·그라디언트 위의 글자나 외곽선 글자처럼 배경색을 알 수 없어 사람이 봐야 하는 글자 수예요.",
            "큰 글씨에서 문구가 잘리거나 넘치는지는 편집 화면의 점검 패널(문구 탭)이 캔버스를 실제로 키워서 재요."
        ]),
    );
    report
}
