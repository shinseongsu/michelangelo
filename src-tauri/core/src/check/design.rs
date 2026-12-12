//! 디자인 점검: values written by hand where a design value (token) has the same or a close value,
//! how much of the document uses tokens (coverage), values that repeat often enough to become tokens,
//! screen pattern rules (where a screen's primary action goes), and frames that copy a main
//! component instead of being an instance of it ([`super::detached`]).

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::color::{self, Rgba};
use super::walk::{layer_index, spots, Loc, Spot};
use super::{display_name, josa, short, Config, Finding, Fix, Report, Severity};
use crate::doc::canvas_pages;
use crate::js;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cat {
    Color,
    Radius,
    Spacing,
    FontSize,
}

impl Cat {
    const ALL: [Cat; 4] = [Cat::Color, Cat::Radius, Cat::Spacing, Cat::FontSize];

    fn key(self) -> &'static str {
        match self {
            Cat::Color => "color",
            Cat::Radius => "radius",
            Cat::Spacing => "spacing",
            Cat::FontSize => "fontSize",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Cat::Color => "token-color",
            Cat::Radius => "token-radius",
            Cat::Spacing => "token-spacing",
            Cat::FontSize => "token-font-size",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Cat::Color => "색",
            Cat::Radius => "모서리",
            Cat::Spacing => "간격",
            Cat::FontSize => "글자 크기",
        }
    }
}

const COLOR_PROPS: [&str; 15] = [
    "color",
    "background",
    "backgroundColor",
    "borderColor",
    "border",
    "borderTop",
    "borderRight",
    "borderBottom",
    "borderLeft",
    "outline",
    "outlineColor",
    "boxShadow",
    "textShadow",
    "fill",
    "stroke",
];
const RADIUS_PROPS: [&str; 5] = ["borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius"];
const SPACING_STYLE: [&str; 13] = [
    "padding",
    "paddingTop",
    "paddingRight",
    "paddingBottom",
    "paddingLeft",
    "margin",
    "marginTop",
    "marginRight",
    "marginBottom",
    "marginLeft",
    "gap",
    "rowGap",
    "columnGap",
];
const SPACING_LAYOUT: [&str; 7] = ["gap", "rowGap", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];

/// A token as the checks compare it: its value in the document's theme.
struct Token {
    id: String,
    name: String,
    color: Option<Rgba>,
    number: Option<f64>,
    cats: Vec<Cat>,
    shown: String,
}

/// What a number token is for: its `use` field, else words in its id or name, else anything.
fn number_uses(t: &Map<String, Value>) -> Vec<Cat> {
    let parse = |s: &str| match s {
        "radius" => Some(Cat::Radius),
        "spacing" => Some(Cat::Spacing),
        "fontSize" => Some(Cat::FontSize),
        _ => None,
    };
    let given: Vec<Cat> = match t.get("use") {
        Some(Value::String(s)) => parse(s).into_iter().collect(),
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).filter_map(parse).collect(),
        _ => vec![],
    };
    if !given.is_empty() {
        return given;
    }
    let words = format!("{} {}", js::string(t.get("id")), js::string(t.get("name"))).to_lowercase();
    let has = |list: &[&str]| list.iter().any(|w| words.contains(w));
    let mut out = Vec::new();
    if has(&["radius", "round", "corner", "모서리", "둥글"]) {
        out.push(Cat::Radius);
    }
    if has(&["space", "spacing", "gap", "pad", "margin", "inset", "gutter", "간격", "여백"]) {
        out.push(Cat::Spacing);
    }
    if has(&["font", "text", "type", "heading", "title", "body", "caption", "글자", "글씨"]) {
        out.push(Cat::FontSize);
    }
    if out.is_empty() {
        vec![Cat::Radius, Cat::Spacing, Cat::FontSize]
    } else {
        out
    }
}

fn tokens(doc: &Value) -> Vec<Token> {
    let empty = Map::new();
    let applied = crate::modes::applied(doc.as_object().unwrap_or(&empty));
    let chosen = crate::modes::selected(&applied);
    let mut out = Vec::new();
    for t in applied.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
        let Some(shown) = crate::modes::value_with(t, &chosen) else { continue };
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or_default();
        let number = match shown {
            Value::Number(n) => n.as_f64(),
            Value::String(s) if kind == "number" => s.trim().parse().ok(),
            _ => None,
        };
        let token = Token {
            id: js::string(t.get("id")),
            name: js::string(js::nullish(t.get("name")).or(t.get("id"))),
            color: if kind == "color" { shown.as_str().and_then(color::parse) } else { None },
            number: if kind == "number" { number } else { None },
            cats: if kind == "color" { vec![Cat::Color] } else { number_uses(t) },
            shown: js::string(Some(shown)),
        };
        out.push(token);
    }
    out
}

/// Counts for coverage: values bound to a token and values written by hand.
#[derive(Default, Clone, Copy)]
struct Count {
    bound: usize,
    raw: usize,
}

#[derive(Default)]
struct Tally {
    doc: HashMap<Cat, Count>,
    pages: HashMap<String, HashMap<Cat, Count>>,
    /// Hand-written values without a token of the same value, with how often each appears.
    candidates: HashMap<Cat, HashMap<String, usize>>,
}

impl Tally {
    fn add(&mut self, page: &str, cat: Cat, bound: bool) {
        for c in [self.doc.entry(cat).or_default(), self.pages.entry(page.to_string()).or_default().entry(cat).or_default()] {
            if bound {
                c.bound += 1;
            } else {
                c.raw += 1;
            }
        }
    }

    fn json(counts: &HashMap<Cat, Count>) -> Value {
        let mut out = Map::new();
        for cat in Cat::ALL {
            let c = counts.get(&cat).copied().unwrap_or_default();
            let total = c.bound + c.raw;
            let rate = if total == 0 { Value::Null } else { json!(js::round(c.bound as f64 / total as f64, 3)) };
            out.insert(cat.key().into(), json!({ "tokens": c.bound, "total": total, "rate": rate }));
        }
        Value::Object(out)
    }
}

fn token_refs(s: &str) -> usize {
    s.matches("var(--token-").count()
}

/// Where a hand-written value is: the property as people read it, its JSON location, and the value there.
struct Site<'a> {
    prop: &'a str,
    at: Loc,
    current: &'a Value,
}

struct Ctx<'a> {
    config: &'a Config,
    tokens: Vec<Token>,
    tally: Tally,
    findings: Vec<Finding>,
}

impl Ctx<'_> {
    /// One hand-written value: counts it, and suggests the token with the same or the closest value.
    fn raw(&mut self, spot: &Spot, cat: Cat, site: Site, written: &str, fix_for: impl Fn(&str) -> Fix) {
        let Site { prop, at: value_loc, current } = site;
        self.tally.add(&spot.page, cat, false);
        let found = match cat {
            Cat::Color => color::parse(written).and_then(|c| self.closest_color(&c)),
            _ => px(written).and_then(|n| self.closest_number(cat, n)),
        };
        let normalized = match cat {
            Cat::Color => color::parse(written).map(|c| c.hex()).unwrap_or_else(|| written.to_string()),
            _ => px(written).map(short).unwrap_or_else(|| written.to_string()),
        };
        let exact = found.is_some_and(|(_, exact)| exact);
        if !exact {
            *self.tally.candidates.entry(cat).or_default().entry(normalized).or_default() += 1;
        }
        let severity = self.config.severity(cat.rule());
        let Some((i, exact)) = found else { return };
        if severity == Severity::Off {
            return;
        }
        let token = &self.tokens[i];
        let name = spot.layer.or(Some(spot.obj)).map(|l| display_name(l, &spot.id)).unwrap_or_else(|| spot.id.clone());
        let binding = format!("var(--token-{})", token.id);
        let message = if exact {
            format!("'{name}'의 {prop} {written}{} 토큰 '{}'의 값({})과 같아요. 토큰으로 바꾸세요.", josa(written, "은", "는"), token.name, token.shown)
        } else {
            format!(
                "'{name}'의 {prop} {written}{} 토큰 '{}'의 값({})과 비슷해요. 일부러 다르게 쓴 게 아니면 토큰으로 바꾸세요.",
                josa(written, "은", "는"),
                token.name,
                token.shown
            )
        };
        let mut f = Finding::new(cat.rule(), if exact { severity } else { Severity::Info }, spot.id.clone(), &spot.page, value_loc, message);
        f.context = spot.context.clone();
        f.current = Some(current.clone());
        f.suggestion = Some(binding.clone());
        f.token = Some(token.id.clone());
        f.fix = Some(fix_for(&binding));
        f.safe = exact;
        f.extra.insert("category".into(), json!(cat.key()));
        self.findings.push(f);
    }

    fn closest_color(&self, c: &Rgba) -> Option<(usize, bool)> {
        let (i, d) = self.tokens.iter().enumerate().filter_map(|(i, t)| t.color.map(|tc| (i, tc.distance(c)))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        if self.tokens[i].color.is_some_and(|tc| tc.same(c)) {
            Some((i, true))
        } else {
            // About 2.3 is the smallest difference people notice; closer than that is likely the same color.
            (d < 2.3).then_some((i, false))
        }
    }

    fn closest_number(&self, cat: Cat, n: f64) -> Option<(usize, bool)> {
        let (i, d) = self
            .tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| t.cats.contains(&cat))
            .filter_map(|(i, t)| t.number.map(|v| (i, (v - n).abs())))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        if d < 0.01 {
            Some((i, true))
        } else {
            (d <= (n.abs() * 0.1).max(1.0)).then_some((i, false))
        }
    }
}

/// A px length: a number, or `"12px"` / `"12"`.
fn px(s: &str) -> Option<f64> {
    let t = s.trim();
    t.strip_suffix("px").unwrap_or(t).trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Space-separated parts of a CSS length list, with byte offsets, skipping `/`.
fn parts(s: &str) -> Vec<&str> {
    s.split(|c: char| c.is_whitespace() || c == '/').filter(|p| !p.is_empty()).collect()
}

fn check_lengths(ctx: &mut Ctx, spot: &Spot, cat: Cat, prop: &str, at: Loc, v: &Value) {
    match v {
        Value::Number(n) => {
            let n = n.as_f64().unwrap_or(0.0);
            if n > 0.0 {
                let written = short(n);
                let fix_loc = at.clone();
                ctx.raw(spot, cat, Site { prop, at, current: v }, &written, |b| Fix::set(fix_loc.clone(), json!(b)));
            }
        }
        Value::String(s) => {
            ctx.tally_bound(spot, cat, token_refs(s));
            if s.contains("var(") || s.contains("calc(") {
                return;
            }
            for part in parts(s) {
                if part.ends_with('%') || px(part).is_none_or(|n| n <= 0.0) {
                    continue;
                }
                let (fix_loc, owned) = (at.clone(), part.to_string());
                ctx.raw(spot, cat, Site { prop, at: at.clone(), current: v }, part, |b| {
                    if owned.trim() == s.trim() {
                        Fix::set(fix_loc.clone(), json!(b))
                    } else {
                        Fix::replace(fix_loc.clone(), &owned, b, true, false)
                    }
                });
            }
        }
        _ => {}
    }
}

impl Ctx<'_> {
    fn tally_bound(&mut self, spot: &Spot, cat: Cat, n: usize) {
        for _ in 0..n {
            self.tally.add(&spot.page, cat, true);
        }
    }
}

fn check_spot(ctx: &mut Ctx, spot: &Spot) {
    let style = spot.obj.get("style").and_then(Value::as_object);
    let style_loc = spot.loc.key("style");
    for (k, v) in style.map(js::entries).unwrap_or_default() {
        let at = style_loc.key(k);
        if COLOR_PROPS.contains(&k.as_str()) {
            let Some(s) = v.as_str() else { continue };
            if s.starts_with("data:") {
                continue;
            }
            ctx.tally_bound(spot, Cat::Color, token_refs(s));
            for found in color::find_colors(s) {
                let whole = found.text.trim() == s.trim();
                let (fix_loc, text) = (at.clone(), found.text.clone());
                ctx.raw(spot, Cat::Color, Site { prop: k, at: at.clone(), current: v }, &found.text, |b| {
                    if whole {
                        Fix::set(fix_loc.clone(), json!(b))
                    } else {
                        Fix::replace(fix_loc.clone(), &text, b, true, false)
                    }
                });
            }
        } else if RADIUS_PROPS.contains(&k.as_str()) {
            check_lengths(ctx, spot, Cat::Radius, k, at, v);
        } else if SPACING_STYLE.contains(&k.as_str()) {
            check_lengths(ctx, spot, Cat::Spacing, k, at, v);
        } else if k == "fontSize" {
            check_lengths(ctx, spot, Cat::FontSize, k, at, v);
        }
    }
    // A stack's gap and padding are numbers in `layout`; a token binds them through `style` with the same name.
    let Some(layout) = spot.obj.get("layout").and_then(Value::as_object) else { return };
    for k in SPACING_LAYOUT {
        let Some(v) = layout.get(k).filter(|v| v.is_number()) else { continue };
        if style.is_some_and(|s| s.contains_key(k)) {
            continue;
        }
        let n = v.as_f64().unwrap_or(0.0);
        if n <= 0.0 {
            continue;
        }
        let fix_loc = style_loc.key(k);
        ctx.raw(spot, Cat::Spacing, Site { prop: &format!("layout.{k}"), at: spot.loc.key("layout").key(k), current: v }, &short(n), |b| {
            Fix::set(fix_loc.clone(), json!(b))
        });
    }
}

/// Words that mark the primary action, matched in a layer's name, id, component, and variant values.
fn is_primary(node: &Map<String, Value>, index: &HashMap<&str, &Map<String, Value>>, names: &[String]) -> bool {
    let main = node.get("componentId").and_then(Value::as_str).and_then(|c| index.get(c));
    let mut words = vec![js::string(node.get("name")), js::string(node.get("id")), js::string(node.get("componentId"))];
    if let Some(main) = main {
        words.push(js::string(main.get("name")));
    }
    for v in node.get("values").and_then(Value::as_object).into_iter().flat_map(|m| m.values()) {
        words.push(js::string(Some(v)));
    }
    let words = words.join(" ").to_lowercase();
    names.iter().any(|n| words.contains(n.as_str()))
}

/// The first primary action under `node`, with the chain of layers from the frame down to it.
fn find_primary<'a>(
    node: &'a Map<String, Value>,
    index: &HashMap<&str, &Map<String, Value>>,
    names: &[String],
    chain: &mut Vec<&'a Map<String, Value>>,
) -> bool {
    for child in node.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
        if child.get("hidden").is_some_and(|h| h == true) {
            continue;
        }
        chain.push(child);
        if is_primary(child, index, names) || find_primary(child, index, names, chain) {
            return true;
        }
        chain.pop();
    }
    false
}

/// Whether each step from the frame down keeps the layer at the bottom (or top) of its parent.
fn placed(frame: &Map<String, Value>, chain: &[&Map<String, Value>], bottom: bool) -> bool {
    let mut parent = frame;
    for child in chain {
        let pin = child.get("pin");
        let pinned = |side: &str| pin.and_then(|p| p.get(side)).is_some_and(Value::is_number);
        let pos = child.get("position").and_then(Value::as_str);
        if matches!(pos, Some("fixed" | "absolute" | "sticky")) && pinned(if bottom { "bottom" } else { "top" }) {
            return true;
        }
        let layout = parent.get("layout").filter(|l| l.is_object());
        let in_flow = layout.is_some() && !matches!(pos, Some("absolute" | "fixed"));
        if in_flow {
            if layout.and_then(|l| l.get("direction")).is_some_and(|d| d == "column") {
                let visible: Vec<&Map<String, Value>> = parent
                    .get("children")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_object)
                    .filter(|c| !c.get("hidden").is_some_and(|h| h == true) && !matches!(c.get("position").and_then(Value::as_str), Some("absolute" | "fixed")))
                    .collect();
                let end = if bottom { visible.last() } else { visible.first() };
                if !end.is_some_and(|e| std::ptr::eq(*e, *child)) {
                    return false;
                }
            }
        } else {
            let num = |m: &Map<String, Value>, k: &str| js::finite(m.get(k)).unwrap_or(0.0);
            let (y, h, ph) = (num(child, "y"), num(child, "height"), num(parent, "height"));
            if ph > 0.0 && ((bottom && y + h < ph * 0.75) || (!bottom && y > ph * 0.25)) {
                return false;
            }
        }
        parent = child;
    }
    true
}

fn check_patterns(doc: &Value, config: &Config, page: Option<&str>, out: &mut Vec<Finding>) {
    let severity = config.severity("pattern-primary-action");
    if severity == Severity::Off || config.patterns.is_empty() {
        return;
    }
    let index = layer_index(doc);
    for spot in spots(doc, page).iter().filter(|s| !s.is_override && !config.skips(&s.page)) {
        let Some(pattern) = spot.obj.get("pattern").and_then(Value::as_str) else { continue };
        let Some((_, place)) = config.patterns.iter().find(|(p, _)| p == pattern) else { continue };
        let bottom = place == "bottom";
        let name = display_name(spot.obj, &spot.id);
        let mut chain = Vec::new();
        let where_ = if bottom { "아래" } else { "위" };
        if !find_primary(spot.obj, &index, &config.primary_names, &mut chain) {
            let names = config.primary_names.join(", ");
            let message = format!("'{name}' 화면({pattern} 패턴)에서 주요 버튼을 찾지 못했어요. 주요 버튼의 이름에 {names} 중 하나를 넣으면 위치를 확인해요.");
            out.push(Finding::new("pattern-primary-action", Severity::Info, spot.id.clone(), &spot.page, spot.loc.clone(), message));
            continue;
        }
        if placed(spot.obj, &chain, bottom) {
            continue;
        }
        let target = chain.last().expect("found");
        let id = js::string(target.get("id"));
        let message = format!(
            "'{name}' 화면은 {pattern} 패턴이라 주요 버튼이 화면 {where_}에 있어야 해요. '{}'{} {where_}쪽으로 옮기세요.",
            display_name(target, &id),
            josa(&display_name(target, &id), "을", "를")
        );
        let mut f = Finding::new("pattern-primary-action", severity, id, &spot.page, spot.loc.clone(), message);
        f.extra.insert("pattern".into(), json!(pattern));
        f.extra.insert("screen".into(), json!(spot.id));
        out.push(f);
    }
}

pub fn check(doc: &Value, config: &Config, page: Option<&str>) -> Report {
    let mut ctx = Ctx { config, tokens: tokens(doc), tally: Tally::default(), findings: Vec::new() };
    for spot in spots(doc, page).into_iter().filter(|s| !config.skips(&s.page)) {
        check_spot(&mut ctx, &spot);
    }
    check_patterns(doc, config, page, &mut ctx.findings);
    super::detached::check(doc, config, page, &mut ctx.findings);
    let mut report = Report { findings: ctx.findings, extra: Map::new() };
    let pages: Vec<Value> = canvas_pages(doc)
        .into_iter()
        .filter(|(id, _)| page.is_none_or(|p| p == id) && !config.skips(id))
        .map(|(id, name)| {
            let counts = ctx.tally.pages.get(&id).cloned().unwrap_or_default();
            json!({ "id": id, "name": name, "coverage": Tally::json(&counts) })
        })
        .collect();
    report.extra.insert("coverage".into(), json!({ "document": Tally::json(&ctx.tally.doc), "pages": pages }));
    let mut candidates = Map::new();
    for cat in Cat::ALL {
        let mut list: Vec<(&String, &usize)> = ctx.tally.candidates.get(&cat).map(|m| m.iter().filter(|(_, n)| **n >= 3).collect()).unwrap_or_default();
        list.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let top: Vec<Value> = list.into_iter().take(5).map(|(v, n)| json!({ "value": v, "count": n })).collect();
        if !top.is_empty() {
            candidates.insert(cat.key().into(), Value::Array(top));
        }
    }
    if !candidates.is_empty() {
        report.extra.insert("candidates".into(), Value::Object(candidates));
        report.extra.insert(
            "notes".into(),
            json!([format!(
                "토큰 후보(candidates)는 토큰 없이 자주 쓴 값이에요. {} 토큰으로 만들면 한 곳에서 고칠 수 있어요.",
                Cat::ALL.map(Cat::label).join("·")
            )]),
        );
    }
    report
}
