//! From the design to the [`ir`](super::ir) tree: one walk over the expanded layers (instances
//! already replaced by their main's layers, as the exported site draws them) that writes a CSS class
//! per layer and, for each other look of a layer (a breakpoint, a hovered or pressed state, another
//! variant), only the declarations that change, as the exported site does.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::ir::{kebab, Action, Attr, El, Event, Expr, Import, Item, Names, Sheet, Text, Use, Var};
use super::FIELD;
use crate::css::{block, declarations, delta, node_css};
use crate::doc::find_node;
use crate::export::{effect_rules, safe_url};
use crate::js;
use crate::media::is_media;
use crate::motion::{legacy_hover, timing, Timing};

pub type Node = Map<String, Value>;

/// Another look of a layer, and where its CSS goes.
#[derive(Clone)]
pub struct View<'a> {
    /// A media query, or else a selector the rule goes under.
    pub media: Option<String>,
    pub scope: String,
    /// The scope is the layer itself (`.x:hover`), not an ancestor (`.root:hover .x`).
    pub own: bool,
    pub node: Option<&'a Value>,
    pub parent: Option<&'a Node>,
    /// The look the change is measured from; the layer itself when `None`.
    pub from: Option<&'a Value>,
    pub from_parent: Option<&'a Node>,
    pub timing: Option<Timing>,
    /// The state variable value this look belongs to, for text that changes with it.
    pub state: Option<(String, Value)>,
}

impl<'a> View<'a> {
    pub fn scoped(scope: String, own: bool, node: &'a Value) -> Self {
        View { media: None, scope, own, node: Some(node), parent: None, from: None, from_parent: None, timing: None, state: None }
    }

    /// The same look one level down: the child at `i`, when the layers line up.
    fn child(&self, i: usize, id: Option<&Value>, by_index: bool) -> Option<View<'a>> {
        let pick = |n: Option<&'a Value>| -> Option<&'a Value> {
            let c = n?.get("children")?.get(i)?;
            (by_index || c.get("id") == id).then_some(c)
        };
        let node = pick(self.node);
        if !by_index && node.is_none() {
            return None;
        }
        let from = if self.from.is_some() { pick(self.from) } else { None };
        if self.from.is_some() && from.is_none() {
            return None;
        }
        Some(View {
            media: self.media.clone(),
            scope: self.scope.clone(),
            own: false,
            node,
            parent: self.node.and_then(Value::as_object),
            from,
            from_parent: self.from.and_then(Value::as_object),
            timing: self.timing.clone(),
            state: self.state.clone(),
        })
    }
}

/// What a layer of a main component stands for in the component's code.
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    Text(String),
    Bool(String),
    Swap(String),
    Slot(String),
}

pub struct Walker<'a> {
    pub mains: &'a Map<String, Value>,
    /// The layers as the design file has them, to read an instance's own values.
    pub raw: &'a [Value],
    pub sheet: Sheet,
    pub names: Names,
    pub prefix: String,
    pub imports: Vec<Import>,
    pub todos: usize,
    pub vars: Vec<Var>,
    /// Plain HTML: connected instances are drawn instead of used.
    pub draw_connected: bool,
    pub bindings: HashMap<String, Vec<Binding>>,
    /// Layer ids of a component view start with this.
    pub strip: String,
    pub notes: Vec<String>,
    /// The root is a site page: it fills the window like the exported page.
    pub page_root: bool,
    var_count: usize,
}

/// Declarations for a layer: the site's CSS without `undefined` and embedded pictures.
pub fn decls_of(node: &Node, parent: Option<&Node>, root: bool, page: bool) -> Vec<(String, String)> {
    let mut css = if root && page { crate::css::page_css(node) } else { node_css(node, parent, true) };
    if root {
        css.shift_remove("left");
        css.shift_remove("top");
        css.shift_remove("right");
        css.shift_remove("bottom");
        css.insert("position".into(), Value::String("relative".into()));
    }
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind == "text" {
        css.insert("margin".into(), Value::from(0));
    }
    if kind == "image" {
        css.insert("display".into(), if js::truthy(node.get("hidden")) { "none" } else { "block" }.into());
        css.insert("objectFit".into(), "cover".into());
    }
    declarations(&css)
        .into_iter()
        .filter(|(_, v)| v != "undefined")
        .map(|(k, v)| if v.contains("url(data:") { (k, "none /* TODO: 내장 이미지를 파일로 옮기세요 */".into()) } else { (k, v) })
        .collect()
}

impl<'a> Walker<'a> {
    pub fn new(mains: &'a Map<String, Value>, raw: &'a [Value], prefix: &str) -> Self {
        let mut names = Names::default();
        let prefix = names.take(prefix);
        Walker {
            mains,
            raw,
            sheet: Sheet::default(),
            names,
            prefix,
            imports: vec![],
            todos: 0,
            vars: vec![],
            draw_connected: false,
            bindings: HashMap::new(),
            strip: String::new(),
            notes: vec![],
            page_root: false,
            var_count: 0,
        }
    }

    fn todo(&mut self, what: String) -> Item {
        self.todos += 1;
        Item::Todo(what)
    }

    fn class_for(&mut self, node: &Node, root: bool) -> String {
        if root {
            return self.prefix.clone();
        }
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        let mut slug = kebab(&js::string(js::nullish(node.get("name")).filter(|n| n.is_string())));
        if slug.len() > 24 {
            slug = slug[..24].trim_end_matches('-').to_string();
        }
        if slug.is_empty() {
            slug = match kind {
                "text" => "text",
                "image" => "image",
                "frame" | "instance" => "box",
                "" => "layer",
                k if is_media(k) => "media",
                _ => "shape",
            }
            .into();
        }
        self.names.take(&format!("{}__{slug}", self.prefix))
    }

    fn bindings_of(&self, node: &Node) -> Vec<Binding> {
        let id = js::string(node.get("id"));
        if self.strip.is_empty() {
            return vec![];
        }
        id.strip_prefix(&self.strip).and_then(|l| self.bindings.get(l)).cloned().unwrap_or_default()
    }

    /// One layer and its children. `root` is the top of the unit; `use_root` lets a connected root become its component.
    pub fn walk(&mut self, value: &'a Value, parent: Option<&'a Node>, views: &[View<'a>], in_link: bool, root: bool, use_root: bool) -> Vec<Item> {
        let Some(node) = value.as_object() else { return vec![] };
        let bindings = if root { vec![] } else { self.bindings_of(node) };
        if !bindings.is_empty() {
            return self.bound(node, parent, views, in_link, &bindings);
        }
        if (use_root || !root) && !self.draw_connected && node.contains_key("instanceOf") && node.get(FIELD).is_some_and(Value::is_object) {
            return vec![Item::Use(self.use_of(node))];
        }
        self.walk_node(node, parent, views, in_link, root, false, None)
    }

    /// A layer a component prop stands for: shown by a boolean, replaced by a swap, filled by a slot, or a text.
    fn bound(&mut self, node: &'a Node, parent: Option<&'a Node>, views: &[View<'a>], in_link: bool, bindings: &[Binding]) -> Vec<Item> {
        let rest: Vec<Binding> = bindings.iter().filter(|b| !matches!(b, Binding::Bool(_))).cloned().collect();
        if let Some(Binding::Bool(prop)) = bindings.iter().find(|b| matches!(b, Binding::Bool(_))) {
            let inner =
                if rest.is_empty() { self.walk_node(node, parent, views, in_link, false, true, None) } else { self.bound(node, parent, views, in_link, &rest) };
            return vec![Item::If(prop.clone(), inner)];
        }
        if let Some(Binding::Swap(prop)) = rest.iter().find(|b| matches!(b, Binding::Swap(_))) {
            let shown = node.contains_key("instanceOf") && node.get(FIELD).is_some_and(Value::is_object);
            let inner = if shown { vec![Item::Use(self.use_of(node))] } else { self.walk_node(node, parent, views, in_link, false, true, None) };
            return vec![Item::Slot(prop.clone(), inner)];
        }
        self.walk_node(node, parent, views, in_link, false, true, rest.first().cloned())
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_node(
        &mut self,
        node: &'a Node,
        parent: Option<&'a Node>,
        views: &[View<'a>],
        in_link: bool,
        root: bool,
        shown: bool,
        binding: Option<Binding>,
    ) -> Vec<Item> {
        if !shown && js::truthy(node.get("hidden")) && views.is_empty() && !root {
            return vec![];
        }
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
        let cls = self.class_for(node, root);
        let mut base = decls_of(node, parent, root, self.page_root);
        if shown {
            base.retain(|(k, v)| !(k == "display" && v == "none"));
        }
        self.sheet.rules.push(format!(".{cls}{{{}}}", block(&base)));
        let mut own_views: Vec<View<'a>> = Vec::new();
        let mut el = El { tag: "div".into(), class: cls.clone(), ..Default::default() };
        // Hover variant and variant interactions of an instance drawn here (the exported site's way).
        if let Some(h) = node.get("hoverState").filter(|h| js::truthy(Some(h))) {
            let own_timing = js::truthy(node.get("transition")).then(|| timing(node.get("transition"), None));
            let mut v = View::scoped(format!(".{cls}:hover"), true, h);
            v.parent = parent;
            v.timing = Some(own_timing.unwrap_or_else(legacy_hover));
            own_views.push(v);
        }
        if let Some(machine) = node.get("machine") {
            self.machine(machine, node, &cls, parent, &mut own_views, &mut el);
        }
        let all: Vec<View<'a>> = views.iter().cloned().chain(own_views.iter().cloned()).collect();
        for v in &all {
            let alt = v.node.and_then(Value::as_object).map(|n| decls_of(n, v.parent, root, self.page_root)).unwrap_or_default();
            let mut alt = alt;
            let mut from = match v.from.and_then(Value::as_object) {
                Some(f) => decls_of(f, v.from_parent, root, self.page_root),
                None => base.clone(),
            };
            // A layer shown by a prop is shown in every look; the prop alone hides it.
            if shown {
                alt.retain(|(k, v)| !(k == "display" && v == "none"));
                from.retain(|(k, v)| !(k == "display" && v == "none"));
            }
            let changes = delta(&from, &alt);
            if changes.is_empty() {
                continue;
            }
            match &v.media {
                Some(q) => self.sheet.media_rule(q, format!(".{cls}{{{changes}}}")),
                None => {
                    let sel = if v.own { v.scope.clone() } else { format!("{} .{cls}", v.scope) };
                    self.sheet.rules.push(format!("{sel}{{{changes}}}"));
                }
            }
        }
        let last_timing = all.iter().rev().find(|v| v.media.is_none()).and_then(|v| v.timing.clone());
        self.sheet.rules.extend(effect_rules(&cls, node, last_timing.as_ref()));

        if let Some(label) = node.get("ariaLabel").and_then(Value::as_str).filter(|l| !l.trim().is_empty()) {
            el.attrs.push(("aria-label".into(), Attr::Static(label.to_string())));
        }
        let mut link_note = None;
        let mut is_link = false;
        if let Some(link) = node.get("link").filter(|l| !in_link && js::truthy(Some(l))) {
            is_link = true;
            el.tag = "a".into();
            if let Some(url) = safe_url(link.get("url"), &["http:", "https:", "mailto:", "tel:"]) {
                let web = url.to_ascii_lowercase().starts_with("http");
                el.attrs.push(("href".into(), Attr::Static(url)));
                if web && link.get("newTab") != Some(&Value::Bool(false)) {
                    el.attrs.push(("target".into(), Attr::Static("_blank".into())));
                    el.attrs.push(("rel".into(), Attr::Static("noopener".into())));
                }
            } else if js::truthy(link.get("frame")) || js::truthy(link.get("section")) {
                let target = js::string(js::nullish(link.get("section")).or(link.get("frame")));
                el.attrs.push(("href".into(), Attr::Static(format!("#{}", js::encode_uri_component(&target)))));
                if js::truthy(link.get("frame")) {
                    link_note = Some(format!("화면 \"{}\"로 가는 링크: 라우터에 맞게 바꾸세요", js::string(link.get("frame"))));
                }
            } else {
                el.tag = "button".into();
                el.attrs.push(("type".into(), Attr::Static("button".into())));
                let what = if js::truthy(link.get("overlay")) {
                    format!("오버레이 \"{}\" 열기", js::string(link.get("overlay")))
                } else {
                    "오버레이 닫기".into()
                };
                link_note = Some(format!("{what}: 상태로 바꾸세요"));
            }
        }
        if is_link && !el.attrs.iter().any(|(n, _)| n == "aria-label") && kind != "text" && !has_text(node) {
            el.attrs.push(("aria-label".into(), Attr::Static(js::string(js::nullish(node.get("name")).or(node.get("id"))))));
        }
        let mut items: Vec<Item> = Vec::new();
        if let Some(note) = link_note {
            items.push(self.todo(note));
        }
        match kind.as_str() {
            "text" => {
                if !is_link {
                    el.tag = "p".into();
                }
                let text = js::nullish(node.get("text")).map(|t| js::string(Some(t))).unwrap_or_default();
                let content = match &binding {
                    Some(Binding::Text(prop)) => Text::Prop(prop.clone()),
                    _ => {
                        let cases: Vec<(Value, String)> = all
                            .iter()
                            .filter_map(|v| {
                                let (var, at) = v.state.clone()?;
                                let t = js::nullish(v.node?.get("text")).map(|t| js::string(Some(t)))?;
                                (t != text).then_some((var, at, t))
                            })
                            .map(|(var, at, t)| {
                                if !self.vars.iter().any(|x| x.name == var) {
                                    return (Value::Null, String::new());
                                }
                                (Value::Array(vec![Value::String(var), at]), t)
                            })
                            .filter(|(k, _)| !k.is_null())
                            .collect();
                        match cases.first().and_then(|(k, _)| k.get(0)).and_then(Value::as_str).map(str::to_string) {
                            Some(var) => Text::ByState {
                                var: var.clone(),
                                cases: cases
                                    .into_iter()
                                    .filter(|(k, _)| k.get(0).and_then(Value::as_str) == Some(&var))
                                    .map(|(k, t)| (k[1].clone(), t))
                                    .collect(),
                                default: text,
                            },
                            None => Text::Static(text),
                        }
                    }
                };
                el.children.push(Item::Text(content));
                items.push(Item::El(el));
                return items;
            }
            "image" => {
                let src = node.get("src").and_then(Value::as_str).map(js::trim).unwrap_or_default().to_string();
                let alt = node.get("alt").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| js::string(node.get("name")));
                let img_attrs = |el: &mut El, src: String| {
                    if !src.is_empty() {
                        el.attrs.push(("src".into(), Attr::Static(src)));
                    }
                    el.attrs.push(("alt".into(), Attr::Static(alt.clone())));
                };
                if src.starts_with("data:") {
                    items.push(self.todo(format!("이미지 \"{}\": 내장 이미지를 파일로 옮기세요", js::string(node.get("name")))));
                    if is_link {
                        let mut img = El { tag: "img".into(), class: cls.clone(), ..Default::default() };
                        img_attrs(&mut img, String::new());
                        el.class = self.names.take(&format!("{cls}-link"));
                        el.children.push(Item::El(img));
                    } else {
                        el.tag = "img".into();
                        img_attrs(&mut el, String::new());
                    }
                } else if is_link {
                    let mut img = El { tag: "img".into(), class: cls.clone(), ..Default::default() };
                    img_attrs(&mut img, src);
                    el.class = self.names.take(&format!("{cls}-link"));
                    el.children.push(Item::El(img));
                } else {
                    el.tag = "img".into();
                    img_attrs(&mut el, src);
                }
                items.push(Item::El(el));
                return items;
            }
            k if is_media(k) => {
                items.push(self.todo(format!("{k} 레이어 \"{}\": 플레이어 컴포넌트를 연결하세요", js::string(node.get("name")))));
                items.push(Item::El(el));
                return items;
            }
            _ => {}
        }
        if node.get("instanceOf").is_some() && !root {
            let main = js::string(node.get("instanceOf"));
            let label = self.mains.get(&main).and_then(|m| js::nullish(m.get("name"))).map(|n| js::string(Some(n))).unwrap_or(main.clone());
            if self.draw_connected && node.get(FIELD).is_some() {
                items.push(Item::Note(format!("코드 컴포넌트 {}: 디자인대로 그렸습니다", component_label(node))));
            } else if !main.is_empty() {
                items.push(self.todo(format!("컴포넌트 \"{label}\"({main})에 코드 연결이 없어 디자인대로 그렸습니다")));
            }
        }
        let children = node.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let mut inner = Vec::new();
        for (i, child) in children.iter().enumerate() {
            let child_views: Vec<View<'a>> = all.iter().filter_map(|v| v.child(i, child.get("id"), v.media.is_some())).collect();
            inner.extend(self.walk(child, Some(node), &child_views, in_link || is_link, false, false));
        }
        match &binding {
            Some(Binding::Slot(prop)) => el.children.push(Item::Slot(prop.clone(), inner)),
            _ => el.children.extend(inner),
        }
        make_pressable(&mut el, &js::string(js::nullish(node.get("name")).or(node.get("id"))), has_text(node));
        items.push(Item::El(el));
        items
    }

    /// Variant interactions of an instance: a state variable, its looks, and the events that change it.
    fn machine(&mut self, machine: &'a Value, node: &Node, cls: &str, parent: Option<&'a Node>, own_views: &mut Vec<View<'a>>, el: &mut El) {
        let Some(views) = machine.get("views").and_then(Value::as_array) else { return };
        // Interactions that never leave the shown variant change nothing, so they need no state.
        if views.len() < 2 {
            return;
        }
        self.var_count += 1;
        let var = format!("v{}", self.var_count);
        self.vars.push(Var { name: var.clone(), init: Value::from(0), from_prop: None });
        el.attrs.push(("data-v".into(), Attr::Dynamic(Expr::Var(var.clone()))));
        let own = js::truthy(node.get("transition")).then(|| timing(node.get("transition"), None));
        for (k, v) in views.iter().enumerate().skip(1) {
            let mut view = View::scoped(format!(".{cls}[data-v=\"{k}\"]"), true, v);
            view.parent = parent;
            view.timing = Some(own.clone().unwrap_or_else(|| timing(None, None)));
            view.state = Some((var.clone(), Value::from(k)));
            own_views.push(view);
        }
        for m in machine.get("moves").and_then(Value::as_array).into_iter().flatten() {
            let ix = &m["ix"];
            let go: Vec<(Value, Value)> = m
                .get("go")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((Value::from(k.parse::<u64>().ok()?), v.clone())))
                .collect();
            let back: Vec<(Value, Value)> = go.iter().filter(|(_, to)| !go.iter().any(|(f, _)| f == to)).map(|(f, t)| (t.clone(), f.clone())).collect();
            let on = ix.get("on").and_then(Value::as_str).unwrap_or("tap");
            let action = |table: Vec<(Value, Value)>| Action { var: var.clone(), table };
            match on {
                "tap" => {
                    let mut table = go.clone();
                    if ix.get("toggle") != Some(&Value::Bool(false)) {
                        table.extend(back.clone());
                    }
                    el.on.push((Event::Click, action(table)));
                }
                "press" => {
                    el.on.push((Event::Down, action(go.clone())));
                    el.on.push((Event::Up, action(back.clone())));
                }
                "mouseEnter" => el.on.push((Event::Enter, action(go.clone()))),
                "mouseLeave" => el.on.push((Event::Leave, action(go.clone()))),
                other => self.notes.push(format!("\"{other}\" 상호작용은 코드로 옮기지 않았습니다 ({})", js::string(node.get("name")))),
            }
        }
    }

    /// An instance of a connected component, with its props read from the drawn layers.
    pub fn use_of(&mut self, node: &'a Node) -> Use {
        let main_id = js::string(node.get("instanceOf"));
        let empty = Node::new();
        let main = self.mains.get(&main_id).and_then(Value::as_object).unwrap_or(&empty);
        let code = node.get(FIELD).and_then(Value::as_object).cloned().unwrap_or_default();
        let package = code.get("package").and_then(Value::as_str).unwrap_or("").to_string();
        let import = code.get("import").or(code.get("component")).and_then(Value::as_str).unwrap_or_default();
        let import = import.split('.').next().unwrap_or_default().to_string();
        if !package.is_empty() && !import.is_empty() {
            let default = js::truthy(code.get("default"));
            if !self.imports.iter().any(|i| i.package == package && i.name == import) {
                self.imports.push(Import { package, name: import, default });
            }
        }
        let tag = code.get("component").or(code.get("import")).and_then(Value::as_str).unwrap_or("Component").to_string();
        let mapping = code.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
        let id = js::string(node.get("id"));
        let raw = find_node(self.raw, &id).and_then(Value::as_object).filter(|r| r.get("type").is_some_and(|t| t == "instance"));
        let kids = node.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let layer = |l: &str| find_node(kids, &format!("{id}{}{l}", crate::resolve::SEP));
        let mut out = Use { tag, ..Default::default() };
        for (k, v) in code.get("fixed").and_then(Value::as_object).into_iter().flatten() {
            out.attrs.push((k.clone(), v.clone()));
        }
        for p in main.get("props").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
            let name = js::string(p.get("name"));
            let Some(m) = mapping.get(&name) else {
                self.todos += 1;
                out.children.insert(0, Item::Todo(format!("속성 \"{name}\"의 코드 대응이 없습니다")));
                continue;
            };
            let prop = js::string(m.get("prop"));
            let l = js::string(p.get("layer"));
            match p.get("type").and_then(Value::as_str).unwrap_or_default() {
                "variant" => {
                    let picked = raw
                        .and_then(|r| r.get("values").and_then(|v| v.get(&name)))
                        .or_else(|| {
                            let vid = raw.and_then(|r| r.get("variant"))?;
                            main.get("variants")?.as_array()?.iter().find(|v| v.get("id") == Some(vid))?.get("values")?.get(&name)
                        })
                        .or_else(|| main.get("values").and_then(|v| v.get(&name)))
                        .or_else(|| p.get("values").and_then(|v| v.get(0)))
                        .cloned();
                    if let Some(v) = picked {
                        let v = m.get("map").and_then(|map| map.get(js::string(Some(&v)))).cloned().unwrap_or(v);
                        out.attrs.push((prop, v));
                    }
                }
                "text" => {
                    let text = js::string(layer(&l).and_then(|n| n.get("text")));
                    if prop == "children" {
                        out.children.push(Item::Text(Text::Static(text)));
                    } else {
                        out.attrs.push((prop, Value::String(text)));
                    }
                }
                "boolean" => out.attrs.push((prop, Value::Bool(!js::truthy(layer(&l).and_then(|n| n.get("hidden")))))),
                "swap" | "slot" => {
                    let Some(target) = layer(&l) else { continue };
                    let items: Vec<Item> = if p.get("type").is_some_and(|t| t == "swap") {
                        self.walk(target, None, &[], false, false, false)
                    } else {
                        let kids = target.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                        kids.iter().flat_map(|c| self.walk(c, target.as_object(), &[], false, false, false)).collect()
                    };
                    if prop == "children" {
                        out.children.extend(items);
                    } else {
                        out.slots.push((prop, items));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Something to tap or press is a button, so it works with the keyboard and screen readers; one that
/// holds links or buttons gets the button role instead. A button without text is named by its layer.
pub fn make_pressable(el: &mut El, label: &str, has_text: bool) {
    el.on.retain(|(_, a)| !a.table.is_empty());
    if el.tag != "div" || !el.on.iter().any(|(e, _)| matches!(e, Event::Click | Event::Down)) {
        return;
    }
    if el.children.iter().any(holds_control) {
        el.attrs.push(("role".into(), Attr::Static("button".into())));
        el.attrs.push(("tabindex".into(), Attr::Static("0".into())));
    } else {
        el.tag = "button".into();
        el.attrs.insert(0, ("type".into(), Attr::Static("button".into())));
    }
    if !has_text && !el.attrs.iter().any(|(n, _)| n == "aria-label") {
        el.attrs.push(("aria-label".into(), Attr::Static(label.to_string())));
    }
}

/// Whether an item is or holds a link or a button (which a button may not contain).
pub fn holds_control(item: &Item) -> bool {
    match item {
        Item::El(e) => e.tag == "a" || e.tag == "button" || e.children.iter().any(holds_control),
        Item::If(_, inner) | Item::Slot(_, inner) => inner.iter().any(holds_control),
        Item::Use(_) => true,
        _ => false,
    }
}

/// Whether a layer shows any text, so a link made of it has a name.
pub fn has_text(node: &Node) -> bool {
    node.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).any(|c| {
        !js::truthy(c.get("hidden"))
            && (c.get("type").is_some_and(|t| t == "text") && js::truthy(c.get("text")) || c.get("alt").is_some_and(|a| js::truthy(Some(a))) || has_text(c))
    })
}

fn component_label(node: &Node) -> String {
    let code = node.get(FIELD);
    let package = code.and_then(|c| c.get("package")).and_then(Value::as_str).unwrap_or_default();
    let name = code.and_then(|c| c.get("component").or(c.get("import"))).and_then(Value::as_str).unwrap_or_default();
    if package.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({package})")
    }
}
