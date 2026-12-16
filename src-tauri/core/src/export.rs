//! The exported site: one self-contained HTML file in which each page frame is a page, breakpoints
//! become media queries, and `runtime.js` (the script inside every exported page) plays interactions
//! and motion. That script reads only `data-*` attributes written here (numbers and strings this
//! file generated or sanitized), so it never evaluates anything from the design file.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::css::{block, declarations, delta, node_css, overlay_css, page_css};
use crate::js::{self, escape_html as esc};
use crate::media::{image_src, is_media, lottie_aspect, media_options, media_src};
use crate::motion::{appear_from, appear_timing, clean_values, legacy_hover, timing, timing_data, transition_decl, Timing, APPEAR_TRIGGERS, PAGE_TRANSITIONS};
use crate::resolve::{breakpoint_view, expand};
use crate::tokens::site_css;

const RUNTIME: &str = include_str!("runtime.js");

const SITE_CSS: &str = concat!(
    ".ovl{position:fixed;inset:0;z-index:1000;display:flex;overflow:auto}",
    ".ovl-center{align-items:center;justify-content:center}.ovl-top{align-items:flex-start;justify-content:center}.ovl-bottom{align-items:flex-end;justify-content:center}",
    ".ovl-left{align-items:center;justify-content:flex-start}.ovl-right{align-items:center;justify-content:flex-end}",
    ".ovl-bg{position:absolute;inset:0}",
    // Page transitions are animated by the script; the browser's own cross-fade would run on top.
    "::view-transition-old(root),::view-transition-new(root){animation:none;mix-blend-mode:normal}",
    // Reduced motion: as in Framer, only opacity animates.
    ".rm *{transition-property:opacity!important}",
);

const EFFECT_PROPS: [&str; 4] = ["transform", "opacity", "background", "box-shadow"];

type Node = Map<String, Value>;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Page,
    Overlay,
    Layer,
}

/// How a layer looks at one breakpoint (`media` is the query).
struct MediaView<'a> {
    media: &'a str,
    node: Option<&'a Value>,
    parent: Option<&'a Node>,
}

/// How a layer looks while the instance it belongs to is hovered (`scope` is `.nX:hover`) or shows
/// another variant (`.nX[data-v="2"]`), with the timing of that change.
#[derive(Clone)]
struct ScopedView<'a> {
    scope: String,
    node: &'a Value,
    parent: Option<&'a Node>,
    timing: Timing,
    /// The instance root's own scope: the selector is the scope itself, not a descendant of it.
    own: bool,
}

fn num(v: Option<&Value>, fallback: f64) -> f64 {
    js::finite(v).unwrap_or(fallback)
}

/// A URL with a prefix from `allowed` (case-insensitive), trimmed.
pub(crate) fn safe_url(url: Option<&Value>, allowed: &[&str]) -> Option<String> {
    let url = url?.as_str()?;
    let trimmed = js::trim(url);
    let lower = trimmed.to_ascii_lowercase();
    (!url.is_empty() && allowed.iter().any(|p| lower.starts_with(p))).then(|| trimmed.to_string())
}

/// Colors and shadows: no characters that could end a declaration or a rule.
fn safe_css(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?;
    let ok = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || js::is_space(c) || "#(),.%-".contains(c));
    ok.then(|| s.to_string())
}

/// JSON for a data attribute; only numbers and strings this file generated go in.
fn data_attr(name: &str, value: &Value) -> String {
    format!("data-{name}=\"{}\"", esc(&js::stringify(value, 0)))
}

fn text_of(v: Option<&Value>) -> String {
    js::nullish(v).map(|v| js::string(Some(v))).unwrap_or_default()
}

/// Hover and press: one rule each, plus the transitions they need.
fn effect_decls(h: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let x = num(h.get("x"), 0.0);
    let y = num(h.get("y"), 0.0);
    let scale = num(h.get("scale"), 1.0);
    let rotate = num(h.get("rotate"), 0.0);
    if x != 0.0 || y != 0.0 || rotate != 0.0 || scale != 1.0 {
        let translate = if x != 0.0 {
            format!("translate({}px,{}px)", js::num(x), js::num(y))
        } else if y != 0.0 {
            format!("translateY({}px)", js::num(y))
        } else {
            String::new()
        };
        let rotate = if rotate != 0.0 { format!("rotate({}deg)", js::num(rotate)) } else { String::new() };
        let parts: Vec<String> = [translate, rotate, format!("scale({})", js::num(scale))].into_iter().filter(|p| !p.is_empty()).collect();
        out.push(format!("transform:{}!important", parts.join(" ")));
    }
    if h.get("opacity").is_some() {
        out.push(format!("opacity:{}!important", js::num(num(h.get("opacity"), 1.0))));
    }
    if let Some(bg) = safe_css(h.get("background")) {
        out.push(format!("background:{bg}!important"));
    }
    if let Some(shadow) = safe_css(h.get("boxShadow")) {
        out.push(format!("box-shadow:{shadow}!important"));
    }
    out
}

fn effect_timing(h: &Value) -> Timing {
    if js::truthy(h.get("transition")) {
        timing(h.get("transition"), None)
    } else {
        legacy_hover()
    }
}

/// Rules for a layer's hover and press effects and its transition. `scoped` is the timing of the
/// variant changes the layer takes part in; the effects' own timings follow it.
pub(crate) fn effect_rules(cls: &str, node: &Node, scoped: Option<&Timing>) -> Vec<String> {
    let mut rules = Vec::new();
    let mut items: Vec<(String, Timing)> = scoped.map(|t| vec![("all".to_string(), t.clone())]).unwrap_or_default();
    let effect = |key: &str| node.get(key).filter(|h| js::truthy(Some(h))).map(|h| (effect_decls(h), h));
    let hover = effect("hover");
    let press = effect("press");
    // The hover effect's timing wins; a layer with only a press effect uses the press timing.
    if let Some((_, h)) = hover.as_ref().filter(|(d, _)| !d.is_empty()).or_else(|| press.as_ref().filter(|(d, _)| !d.is_empty())) {
        items.extend(EFFECT_PROPS.iter().map(|p| (p.to_string(), effect_timing(h))));
    }
    if !items.is_empty() {
        rules.push(format!(".{cls}{{{}}}", transition_decl(&items)));
    }
    if let Some((decls, _)) = hover.as_ref().filter(|(d, _)| !d.is_empty()) {
        rules.push(format!(".{cls}:hover{{{}}}", decls.join(";")));
    }
    if let Some((decls, h)) = press.as_ref().filter(|(d, _)| !d.is_empty()) {
        let t = transition_decl(&EFFECT_PROPS.iter().map(|p| (p.to_string(), effect_timing(h))).collect::<Vec<_>>());
        rules.push(format!(".{cls}:active{{{};{t}}}", decls.join(";")));
    }
    rules
}

fn is_frame(n: &Value) -> bool {
    n.get("type").is_some_and(|t| t == "frame")
}

/// Top-level frames that are site pages; main components and overlays live on the canvas but are not pages.
pub fn site_pages(nodes: &[Value]) -> Vec<&Value> {
    nodes
        .iter()
        .filter(|n| {
            is_frame(n) && !js::truthy(n.get("hidden")) && !js::truthy(n.get("component")) && !js::truthy(n.get("overlay")) && !crate::library::is_generated(n)
        })
        .collect()
}

fn overlay_frames(nodes: &[Value]) -> Vec<&Value> {
    nodes.iter().filter(|n| is_frame(n) && !js::truthy(n.get("component")) && js::truthy(n.get("overlay"))).collect()
}

struct Renderer<'d> {
    doc: &'d Map<String, Value>,
    base_rules: Vec<String>,
    media_rules: Vec<(String, Vec<String>)>,
    assets: Vec<String>,
    asset_index: HashMap<String, usize>,
    counter: usize,
}

impl Renderer<'_> {
    /// Embedded files are written once and shared, so one reused by many instances does not repeat.
    fn asset(&mut self, src: &str) -> usize {
        if let Some(i) = self.asset_index.get(src) {
            return *i;
        }
        let i = self.assets.len();
        self.assets.push(src.to_string());
        self.asset_index.insert(src.to_string(), i);
        i
    }

    fn css_of(kind: Kind, n: &Node, p: Option<&Node>) -> Vec<(String, String)> {
        declarations(&match kind {
            Kind::Page => page_css(n),
            Kind::Overlay => overlay_css(n),
            Kind::Layer => node_css(n, p, true),
        })
    }

    fn render(&mut self, value: &Value, parent: Option<&Node>, variants: &[MediaView], scoped: &[ScopedView], inside_link: bool, kind: Kind) -> String {
        let empty = Node::new();
        let node = value.as_object().unwrap_or(&empty);
        let cls = format!("n{}", self.counter);
        self.counter += 1;
        let is_page = kind == Kind::Page;
        let mut base = Self::css_of(kind, node, parent);
        if js::truthy(node.get("ticker")) {
            match base.iter_mut().find(|(k, _)| k == "overflow") {
                Some(slot) => slot.1 = "hidden".into(),
                None => base.push(("overflow".into(), "hidden".into())),
            }
        }
        self.base_rules.push(format!(".{cls}{{{}}}", block(&base)));
        for v in variants {
            let alt = v.node.and_then(Value::as_object).map(|n| Self::css_of(kind, n, v.parent)).unwrap_or_default();
            let changes = delta(&base, &alt);
            if !changes.is_empty() {
                let rule = format!(".{cls}{{{changes}}}");
                match self.media_rules.iter_mut().find(|(q, _)| q == v.media) {
                    Some((_, rules)) => rules.push(rule),
                    None => self.media_rules.push((v.media.to_string(), vec![rule])),
                }
            }
        }
        // A hover variant or an interaction restyles the instance and its layers; each gets the differences under the instance's scope.
        let own = js::truthy(node.get("transition")).then(|| timing(node.get("transition"), None));
        let mut states: Vec<ScopedView> = scoped.to_vec();
        if let Some(h) = node.get("hoverState").filter(|h| js::truthy(Some(h))) {
            states.push(ScopedView { scope: format!(".{cls}:hover"), node: h, parent, timing: own.clone().unwrap_or_else(legacy_hover), own: true });
        }
        if let Some(views) = node.get("machine").and_then(|m| m.get("views")).and_then(Value::as_array) {
            for (k, v) in views.iter().enumerate().skip(1) {
                states.push(ScopedView {
                    scope: format!(".{cls}[data-v=\"{k}\"]"),
                    node: v,
                    parent,
                    timing: own.clone().unwrap_or_else(|| timing(None, None)),
                    own: true,
                });
            }
        }
        let selector = |h: &ScopedView| if h.own { h.scope.clone() } else { format!("{} .{cls}", h.scope) };
        for h in &states {
            let alt = h.node.as_object().map(|n| declarations(&node_css(n, h.parent, true))).unwrap_or_default();
            let changes = delta(&base, &alt);
            if !changes.is_empty() {
                self.base_rules.push(format!("{}{{{changes}}}", selector(h)));
            }
        }
        self.base_rules.extend(effect_rules(&cls, node, states.last().map(|s| &s.timing)));

        let mut attrs = vec![format!("class=\"{cls}{}\"", if is_page { " page" } else { "" })];
        if is_page {
            attrs.insert(0, format!("id=\"{}\"", esc(&js::string(node.get("id")))));
        } else if js::truthy(node.get("scrollSection")) {
            attrs.insert(0, format!("id=\"{}\"", esc(&js::string(node.get("scrollSection")))));
        }
        if !is_page {
            attrs.push(format!("data-id=\"{}\"", esc(&js::string(node.get("id")))));
        }
        if let Some(label) = node.get("ariaLabel").and_then(Value::as_str).filter(|l| !l.trim().is_empty()) {
            attrs.push(format!("aria-label=\"{}\"", esc(label)));
        }
        if is_page {
            let pt = js::nullish(node.get("pageTransition")).or(self.doc.get("pageTransition"));
            if let Some(pt) = pt.filter(|p| js::truthy(Some(p))) {
                let kind = pt.get("type");
                if !kind.is_some_and(|t| t == "none") && kind.and_then(Value::as_str).is_some_and(|t| PAGE_TRANSITIONS.contains(&t)) {
                    let t = timing(pt.get("transition"), Some(json!({ "type": "ease", "ease": "easeInOut", "duration": 400 })));
                    attrs.push(data_attr("pt", &json!({ "type": kind, "t": timing_data(&t) })));
                }
            }
        }
        if let Some(a) = node.get("appear").filter(|a| js::truthy(Some(a))) {
            let trigger = match a.get("trigger").and_then(Value::as_str) {
                Some("scroll") => "inView",
                Some(t) if APPEAR_TRIGGERS.contains(&t) => t,
                _ => "load",
            };
            let mut data = Map::new();
            data.insert("tr".into(), json!(trigger));
            data.insert("from".into(), appear_from(a));
            if js::truthy(a.get("exit")) {
                data.insert("exit".into(), Value::Object(clean_values(a.get("exit"))));
            }
            data.insert("th".into(), json!(num(a.get("threshold"), 0.15).clamp(0.0, 1.0)));
            data.insert("off".into(), json!(num(a.get("offset"), 0.0)));
            data.insert("rp".into(), json!(a.get("replay") == Some(&Value::Bool(true))));
            data.insert("t".into(), timing_data(&appear_timing(a)));
            attrs.push(data_attr("appear", &Value::Object(data)));
        }
        if let Some(l) = node.get("loop").filter(|l| js::truthy(l.get("to"))) {
            let t = timing(l.get("transition"), Some(json!({ "type": "ease", "ease": "easeInOut", "duration": 1000 })));
            attrs.push(data_attr(
                "loop",
                &json!({ "to": clean_values(l.get("to")), "mirror": l.get("type").is_some_and(|t| t == "mirror"), "t": timing_data(&t) }),
            ));
        }
        if let Some(s) = node.get("scrollTransform").filter(|s| js::truthy(Some(s))) {
            let page = s.get("trigger").is_some_and(|t| t == "page");
            let data = json!({
                "tr": if page { "page" } else { "layer" },
                "s": num(s.get("start"), 0.0),
                "e": num(s.get("end"), if page { 500.0 } else { 1.0 }),
                "from": clean_values(s.get("from")),
                "to": clean_values(s.get("to")),
            });
            attrs.push(data_attr("st", &data));
        }
        if node.contains_key("scrollSpeed") {
            attrs.push(format!("data-ss=\"{}\"", js::num(num(node.get("scrollSpeed"), 1.0))));
        }
        if let Some(t) = node.get("ticker").filter(|t| js::truthy(Some(t))) {
            let dir = t.get("direction").filter(|d| d.as_str().is_some_and(|d| ["left", "right", "up", "down"].contains(&d))).cloned().unwrap_or(json!("left"));
            let mut data = Map::new();
            data.insert("speed".into(), json!(f64::max(1.0, num(t.get("speed"), 50.0))));
            data.insert("dir".into(), dir);
            if t.get("gap").is_some() {
                data.insert("gap".into(), json!(num(t.get("gap"), 0.0)));
            }
            if t.get("hoverSpeed").is_some() {
                data.insert("hover".into(), json!(f64::max(0.0, num(t.get("hoverSpeed"), 0.0))));
            }
            attrs.push(data_attr("ticker", &Value::Object(data)));
        }
        if let Some(t) = node.get("textEffect").filter(|t| js::truthy(Some(t)) && node.get("type").is_some_and(|k| k == "text")) {
            let split = t.get("split").filter(|s| s.as_str().is_some_and(|s| ["char", "word", "line"].contains(&s))).cloned().unwrap_or(json!("word"));
            let from = if js::truthy(t.get("initial")) { Value::Object(clean_values(t.get("initial"))) } else { json!({ "opacity": 0, "y": 12 }) };
            let data = json!({
                "split": split,
                "st": f64::max(0.0, num(t.get("stagger"), 40.0)),
                "tr": if t.get("trigger").is_some_and(|x| x == "inView") { "inView" } else { "load" },
                "rp": t.get("replay") == Some(&Value::Bool(true)),
                "from": from,
                "t": timing_data(&timing(t.get("transition"), None)),
            });
            attrs.push(data_attr("te", &data));
        }
        if let Some(moves) = node.get("machine").and_then(|m| m.get("moves")).and_then(Value::as_array) {
            let list: Vec<Value> = moves
                .iter()
                .map(|m| {
                    let ix = &m["ix"];
                    let mut out = Map::new();
                    if let Some(on) = ix.get("on") {
                        out.insert("on".into(), on.clone());
                    }
                    out.insert("go".into(), m["go"].clone());
                    if ix.get("delay").is_some() {
                        out.insert("d".into(), json!(f64::max(0.0, num(ix.get("delay"), 0.0))));
                    }
                    if ix.get("offset").is_some() {
                        out.insert("off".into(), json!(num(ix.get("offset"), 0.0)));
                    }
                    if js::truthy(ix.get("overlay")) {
                        out.insert("ov".into(), ix["overlay"].clone());
                    }
                    out.insert("tg".into(), json!(ix.get("toggle") != Some(&Value::Bool(false))));
                    out.insert("rp".into(), json!(ix.get("replay") == Some(&Value::Bool(true))));
                    if js::truthy(ix.get("transition")) {
                        out.insert("t".into(), timing_data(&timing(ix.get("transition"), None)));
                    }
                    Value::Object(out)
                })
                .collect();
            attrs.push("data-v=\"0\"".into());
            attrs.push(data_attr("ix", &Value::Array(list)));
            attrs.push(data_attr("t", &timing_data(&own.clone().unwrap_or_else(|| timing(None, None)))));
        }

        let mut tag = "div";
        if let Some(link) = node.get("link").filter(|l| !inside_link && js::truthy(Some(l))) {
            let url = safe_url(link.get("url"), &["http:", "https:", "mailto:", "tel:"]);
            if js::truthy(link.get("close")) {
                tag = "a";
                attrs.push("href=\"#\"".into());
                attrs.push("data-close=\"\"".into());
            } else if js::truthy(link.get("overlay")) {
                tag = "a";
                attrs.push("href=\"#\"".into());
                attrs.push(format!("data-open=\"{}\"", esc(&js::string(link.get("overlay")))));
            } else if js::truthy(link.get("frame")) || js::truthy(link.get("section")) {
                tag = "a";
                let target = js::nullish(link.get("frame")).or(link.get("section"));
                attrs.push(format!("href=\"#{}\"", esc(&js::encode_uri_component(&js::string(target)))));
                if js::truthy(link.get("frame")) {
                    attrs.push(format!("data-goto=\"{}\"", esc(&js::string(link.get("frame")))));
                }
                if js::truthy(link.get("section")) {
                    attrs.push(format!("data-section=\"{}\"", esc(&js::string(link.get("section")))));
                    attrs.push(format!("data-smooth=\"{}\"", if link.get("smooth") == Some(&Value::Bool(false)) { 0 } else { 1 }));
                    attrs.push(format!("data-offset=\"{}\"", js::num(num(link.get("offset"), 0.0))));
                }
            } else if let Some(url) = url {
                tag = "a";
                attrs.push(format!("href=\"{}\"", esc(&url)));
                let lower = url.to_ascii_lowercase();
                if (lower.starts_with("http:") || lower.starts_with("https:")) && link.get("newTab") != Some(&Value::Bool(false)) {
                    attrs.push("target=\"_blank\"".into());
                    attrs.push("rel=\"noopener\"".into());
                }
            }
        }

        let children = node.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let mut content = String::new();
        for (i, child) in children.iter().enumerate() {
            let child_variants: Vec<MediaView> = variants
                .iter()
                .map(|v| MediaView {
                    media: v.media,
                    node: v.node.and_then(|n| n.get("children")).and_then(|c| c.get(i)),
                    parent: v.node.and_then(Value::as_object),
                })
                .collect();
            // A variant may swap a nested instance, so its layers need not line up with these.
            let child_states: Vec<ScopedView> = states
                .iter()
                .filter_map(|h| {
                    let c = h.node.get("children").and_then(|c| c.get(i))?;
                    (c.get("id") == child.get("id")).then(|| ScopedView {
                        scope: h.scope.clone(),
                        node: c,
                        parent: h.node.as_object(),
                        timing: h.timing.clone(),
                        own: false,
                    })
                })
                .collect();
            content.push_str(&self.render(child, Some(node), &child_variants, &child_states, inside_link || tag == "a", Kind::Layer));
        }
        let kind_of = node.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind_of == "text" {
            let text = text_of(node.get("text"));
            content = esc(&text);
            // CSS cannot change text, so each variant's text is rendered too and shown in its scope.
            let alts: Vec<&ScopedView> =
                if js::truthy(node.get("textEffect")) { vec![] } else { states.iter().filter(|h| text_of(h.node.get("text")) != text).collect() };
            if !alts.is_empty() {
                content = format!("<span class=\"t0\">{content}</span>");
                for (i, h) in alts.iter().enumerate() {
                    let sel = selector(h);
                    let n = i + 1;
                    self.base_rules.push(format!(".{cls}>.t{n}{{display:none}}{sel}>.t0{{display:none}}{sel}>.t{n}{{display:inline}}"));
                    content.push_str(&format!("<span class=\"t{n}\">{}</span>", esc(&text_of(h.node.get("text")))));
                }
            }
        }
        let name = esc(&text_of(node.get("name")));
        if kind_of == "image" {
            let src = node.get("src").and_then(Value::as_str).map(js::trim).filter(|s| image_src(s)).unwrap_or_default().to_string();
            let from = if src.starts_with("data:") { format!("data-asset=\"{}\"", self.asset(&src)) } else { format!("src=\"{}\"", esc(&src)) };
            // `alt` describes the picture for screen readers; `""` marks it as decoration. Without it the layer name is read.
            let alt = node.get("alt").and_then(Value::as_str).map(esc).unwrap_or_else(|| name.clone());
            content = format!("<img {from} alt=\"{alt}\" style=\"display:block;width:100%;height:100%;object-fit:cover\">");
        }
        if is_media(kind_of) {
            let o = media_options(node);
            let fill = "display:block;width:100%;height:100%";
            let place = media_src(node).map(|src| if src.starts_with("data:") { Ok(self.asset(&src)) } else { Err(src) });
            content = match place {
                None => String::new(),
                Some(place) => {
                    let mut where_ = Map::new();
                    match &place {
                        Ok(a) => where_.insert("a".into(), json!(a)),
                        Err(src) => where_.insert("src".into(), json!(src)),
                    };
                    match kind_of {
                        "video" => {
                            let from = match &place {
                                Ok(a) => format!("data-asset=\"{a}\""),
                                Err(src) => format!("src=\"{}\"", esc(src)),
                            };
                            let flags: Vec<&str> =
                                [(o.autoplay, "autoplay"), (o.looped, "loop"), (o.muted, "muted"), (o.controls, "controls"), (true, "playsinline")]
                                    .into_iter()
                                    .filter(|(on, _)| *on)
                                    .map(|(_, f)| f)
                                    .collect();
                            let poster = o.poster.as_ref().map(|p| format!(" poster=\"{}\"", esc(p))).unwrap_or_default();
                            let rate = if o.speed != 1.0 { format!(" data-rate=\"{}\"", js::num(o.speed)) } else { String::new() };
                            format!(
                                "<video {from} {}{poster}{rate} preload=\"auto\" aria-label=\"{name}\" style=\"{fill};object-fit:{}\"></video>",
                                flags.join(" "),
                                o.fit
                            )
                        }
                        "lottie" => {
                            let mut data = where_;
                            data.insert("auto".into(), json!(o.autoplay));
                            data.insert("loop".into(), json!(o.looped));
                            data.insert("speed".into(), json!(o.speed));
                            data.insert("par".into(), json!(lottie_aspect(&o.fit)));
                            format!("<div {} role=\"img\" aria-label=\"{name}\" style=\"{fill}\"></div>", data_attr("lottie", &Value::Object(data)))
                        }
                        _ => {
                            let mut data = where_;
                            data.insert("auto".into(), json!(o.autoplay));
                            data.insert("fit".into(), json!(o.fit));
                            for (key, v) in [("ab", &o.artboard), ("sm", &o.state_machine), ("an", &o.animation)] {
                                if let Some(v) = v {
                                    data.insert(key.into(), json!(v));
                                }
                            }
                            format!("<canvas {} role=\"img\" aria-label=\"{name}\" style=\"{fill}\"></canvas>", data_attr("rive", &Value::Object(data)))
                        }
                    }
                }
            };
        }
        format!("<{tag} {}>{content}</{tag}>", attrs.join(" "))
    }
}

/// Builds one self-contained HTML file in which each page frame is a page and breakpoints become media queries.
pub fn export_html(doc: &Value, start_id: Option<&str>) -> String {
    export_html_with(doc, start_id, false)
}

/// [`export_html`]; with `force_modes` the token modes the document shows stay on even when a mode's
/// media query matches (the editor's preview, which follows the mode picked in the editor).
pub fn export_html_with(doc: &Value, start_id: Option<&str>, force_modes: bool) -> String {
    let empty = Map::new();
    let doc_map = doc.as_object().unwrap_or(&empty);
    let nodes = doc_map.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let all = expand(nodes);
    let pages = site_pages(&all);
    let mut r = Renderer { doc: doc_map, base_rules: vec![], media_rules: vec![], assets: vec![], asset_index: HashMap::new(), counter: 0 };

    let mut body = Vec::new();
    for page in &pages {
        // Each breakpoint covers from its own width up to just below the next larger layout.
        let mut sorted: Vec<&Value> = page.get("breakpoints").and_then(Value::as_array).map(|b| b.iter().collect()).unwrap_or_default();
        sorted.sort_by(|a, b| num(b.get("width"), f64::NAN).partial_cmp(&num(a.get("width"), f64::NAN)).unwrap_or(std::cmp::Ordering::Equal));
        let views: Vec<(String, Value)> = sorted
            .iter()
            .enumerate()
            .map(|(i, bp)| {
                let upper = if i == 0 { num(page.get("width"), f64::NAN) } else { num(sorted[i - 1].get("width"), f64::NAN) } - 1.0;
                let width = js::string(bp.get("width"));
                let media = if i == sorted.len() - 1 {
                    format!("(max-width:{}px)", js::num(upper))
                } else {
                    format!("(min-width:{width}px) and (max-width:{}px)", js::num(upper))
                };
                (media, breakpoint_view(page, bp))
            })
            .collect();
        let variants: Vec<MediaView> = views.iter().map(|(media, node)| MediaView { media, node: Some(node), parent: None }).collect();
        body.push(r.render(page, None, &variants, &[], false, Kind::Page));
    }

    let mut overlays = Vec::new();
    for o in overlay_frames(&all).into_iter().filter(|o| !js::truthy(o.get("hidden"))) {
        let empty_opts = Map::new();
        let opts = o.get("overlay").and_then(Value::as_object).unwrap_or(&empty_opts);
        let place = opts.get("placement").and_then(Value::as_str).filter(|p| ["center", "top", "bottom", "left", "right"].contains(p)).unwrap_or("center");
        let backdrop = safe_css(opts.get("backdrop")).unwrap_or_else(|| "rgba(0,0,0,.5)".into());
        let frame = r.render(o, None, &[], &[], false, Kind::Overlay);
        let flag = |key: &str| if opts.get(key) == Some(&Value::Bool(false)) { 0 } else { 1 };
        overlays.push(format!(
            "<div class=\"ovl off ovl-{place}\" id=\"{}\" data-overlay=\"\" role=\"dialog\" aria-modal=\"true\" data-bgclose=\"{}\" data-esc=\"{}\"><div class=\"ovl-bg\" style=\"background:{}\"></div>{frame}</div>",
            esc(&js::string(o.get("id"))),
            flag("closeOnBackdrop"),
            flag("closeOnEsc"),
            esc(&backdrop)
        ));
    }

    let media: String = r.media_rules.iter().map(|(q, rules)| format!("@media {q}{{{}}}", rules.concat())).collect();
    let start = match start_id {
        Some(s) if !s.is_empty() && pages.iter().any(|p| p.get("id").is_some_and(|id| id == s)) => s.to_string(),
        _ => pages.first().map(|p| text_of(p.get("id"))).unwrap_or_default(),
    };
    let reduced = doc_map.get("reducedMotion").and_then(Value::as_str).filter(|r| ["user", "ignore", "always"].contains(r)).unwrap_or("user");
    let tokens = site_css(doc_map, force_modes);
    let title = pages.first().and_then(|p| js::nullish(p.get("name"))).map(|n| js::string(Some(n))).unwrap_or_else(|| "Site".into());
    let assets = if r.assets.is_empty() {
        String::new()
    } else {
        let list = js::stringify(&json!(r.assets), 0).replace("</", "<\\/");
        format!(
            "<script>(()=>{{const A=window.__assets={list};document.querySelectorAll('[data-asset]').forEach((e)=>{{e.src=A[+e.dataset.asset]}})}})()</script>"
        )
    };
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title>\n<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&display=swap\">\n<style>{tokens}*{{box-sizing:border-box}}body{{margin:0;font-family:Inter,system-ui,sans-serif}}a{{color:inherit;text-decoration:none}}.off{{display:none!important}}{SITE_CSS}{}{media}</style>\n</head><body data-start=\"{}\" data-rm=\"{reduced}\">\n{}\n{}\n{assets}\n<script>{RUNTIME}</script></body></html>",
        esc(&title),
        r.base_rules.concat(),
        esc(&start),
        body.join("\n"),
        overlays.join("\n"),
    )
}
