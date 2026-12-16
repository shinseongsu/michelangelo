//! Writing a [`Unit`] out as React (TSX), Vue (single-file component with `<script setup>`),
//! Svelte 5, or plain HTML (a page, or a custom element for a component). Every framework shares
//! the same CSS: one file of classes next to the code, or the component's `<style>` block, plus
//! `tokens.css` with the design values.

use serde_json::Value;

use super::ir::{kebab, Action, Attr, El, Event, Expr, File, Item, PropKind, Text, Unit, Use};
use crate::js;

/// A JavaScript literal that is safe inside a double-quoted HTML attribute too.
pub fn lit(v: &Value) -> String {
    match v {
        Value::String(s) => {
            let mut out = String::from("'");
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\'' => out.push_str("\\'"),
                    '"' => out.push_str("\\u0022"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '<' => out.push_str("\\u003c"),
                    '&' => out.push_str("\\u0026"),
                    '{' => out.push_str("\\u007b"),
                    '}' => out.push_str("\\u007d"),
                    c => out.push(c),
                }
            }
            out.push('\'');
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(lit).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => {
            let parts: Vec<String> = m.iter().map(|(k, v)| format!("{}: {}", lit(&Value::String(k.clone())), lit(v))).collect();
            format!("{{ {} }}", parts.join(", "))
        }
        other => js::stringify(other, 0),
    }
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

fn pad(d: usize) -> String {
    "  ".repeat(d)
}

/// Text that markup would change (line breaks, runs of spaces, edges) is written as an expression.
fn plain_text(s: &str) -> bool {
    !s.is_empty() && !s.contains('\n') && s == s.trim() && !s.contains("  ")
}

fn union(values: &[Value]) -> String {
    if values.is_empty() {
        return "string".into();
    }
    values.iter().map(lit).collect::<Vec<_>>().join(" | ")
}

/// The next-value expression of an action, as JavaScript: `({ a: b })[x] ?? x`.
fn table(a: &Action, current: &str) -> String {
    let pairs: Vec<String> = a.table.iter().map(|(from, to)| format!("{}: {}", lit(&Value::String(js::string(Some(from)))), lit(to))).collect();
    format!("({{ {} }})[{current}] ?? {current}", pairs.join(", "))
}

/// [`table`] for TypeScript: the lookup keeps the variable's type.
fn typed_table(a: &Action) -> String {
    let pairs: Vec<String> = a.table.iter().map(|(from, to)| format!("{}: {}", lit(&Value::String(js::string(Some(from)))), lit(to))).collect();
    format!("({{ {} }} as Record<string, typeof v>)[String(v)] ?? v", pairs.join(", "))
}

/// Actions by event; actions of one event on the same variable become one lookup (the first rule
/// for a value wins), so two taps written as 1 → 2 and 2 → 3 move one step per tap.
/// [`typed_table`] reading the variable itself (Vue and Svelte templates).
fn var_table(a: &Action) -> String {
    let pairs: Vec<String> = a.table.iter().map(|(from, to)| format!("{}: {}", lit(&Value::String(js::string(Some(from)))), lit(to))).collect();
    format!("({{ {} }} as Record<string, typeof {v}>)[String({v})] ?? {v}", pairs.join(", "), v = a.var)
}

fn group(on: &[(Event, Action)]) -> Vec<(Event, Vec<Action>)> {
    let mut out: Vec<(Event, Vec<Action>)> = Vec::new();
    for (e, a) in on {
        let list = match out.iter_mut().find(|(x, _)| x == e) {
            Some((_, list)) => list,
            None => {
                out.push((*e, vec![]));
                &mut out.last_mut().expect("just pushed").1
            }
        };
        match list.iter_mut().find(|x| x.var == a.var) {
            Some(merged) => {
                for (from, to) in &a.table {
                    if !merged.table.iter().any(|(f, _)| f == from) {
                        merged.table.push((from.clone(), to.clone()));
                    }
                }
            }
            None => list.push(a.clone()),
        }
    }
    out
}

fn expr(e: &Expr) -> String {
    match e {
        Expr::Prop(p) | Expr::Var(p) => p.clone(),
        Expr::Is(p, v) => format!("{p} === {}", lit(v)),
    }
}

fn by_state(var: &str, cases: &[(Value, String)], default: &str) -> String {
    let mut out = String::new();
    for (at, t) in cases {
        out.push_str(&format!("{var} === {} ? {} : ", lit(at), lit(&Value::String(t.clone()))));
    }
    out.push_str(&lit(&Value::String(default.to_string())));
    out
}

fn header(unit: &Unit, line: &str) -> Vec<String> {
    let mut out = Vec::new();
    if unit.todos > 0 {
        out.push(format!("{line} TODO {}곳: 코드 연결이 없거나 직접 옮겨야 하는 부분입니다.", unit.todos));
    }
    for n in &unit.notes {
        out.push(format!("{line} {n}"));
    }
    out
}

fn has_tag(items: &[Item], tag: &str) -> bool {
    items.iter().any(|i| match i {
        Item::El(e) => e.tag == tag || has_tag(&e.children, tag),
        Item::If(_, inner) | Item::Slot(_, inner) => has_tag(inner, tag),
        Item::Use(u) => has_tag(&u.children, tag) || u.slots.iter().any(|(_, s)| has_tag(s, tag)),
        _ => false,
    })
}

/// Browser defaults the design does not have: link colors and button chrome. `:where()` keeps these
/// below every class rule.
fn base_css(unit: &Unit) -> String {
    let c = &unit.class;
    let reset = "{appearance:none;border:0;padding:0;margin:0;background:none;font:inherit;color:inherit;text-align:inherit;cursor:pointer}";
    let root = root_el(unit);
    let inner: Vec<Item> = root.map(|r| r.children.clone()).unwrap_or_default();
    let mut out = String::new();
    if has_tag(&inner, "a") {
        out.push_str(&format!(":where(.{c}) a{{color:inherit;text-decoration:none}}"));
    }
    if root.is_some_and(|r| r.tag == "a") {
        out.push_str(&format!(":where(a.{c}){{color:inherit;text-decoration:none}}"));
    }
    if has_tag(&inner, "button") {
        out.push_str(&format!(":where(.{c}) button{reset}"));
    }
    if root.is_some_and(|r| r.tag == "button") {
        out.push_str(&format!(":where(button.{c}){reset}"));
    }
    out
}

fn sheet_text(unit: &Unit) -> String {
    let mut s = unit.sheet.clone();
    s.rules.insert(0, base_css(unit));
    s.text()
}

fn root_el(unit: &Unit) -> Option<&El> {
    unit.root.iter().find_map(|i| if let Item::El(e) = i { Some(e) } else { None })
}

fn import_lines(unit: &Unit) -> Vec<String> {
    let mut packages: Vec<&str> = unit.imports.iter().map(|i| i.package.as_str()).collect();
    packages.sort();
    packages.dedup();
    packages
        .into_iter()
        .map(|pkg| {
            let default = unit.imports.iter().find(|i| i.package == pkg && i.default).map(|i| i.name.clone());
            let named: Vec<String> = unit.imports.iter().filter(|i| i.package == pkg && !i.default).map(|i| i.name.clone()).collect();
            let mut parts = Vec::new();
            if let Some(d) = default {
                parts.push(d);
            }
            if !named.is_empty() {
                parts.push(format!("{{ {} }}", named.join(", ")));
            }
            format!("import {} from {};", parts.join(", "), lit(&Value::String(pkg.to_string())))
        })
        .collect()
}

// ---------------------------------------------------------------- React

struct React<'u> {
    unit: &'u Unit,
}

fn setter(var: &str) -> String {
    let mut c = var.chars();
    format!("set{}{}", c.next().map(|f| f.to_ascii_uppercase().to_string()).unwrap_or_default(), c.as_str())
}

impl React<'_> {
    fn attr(name: &str, a: &Attr) -> String {
        let name = if name == "tabindex" { "tabIndex" } else { name };
        match a {
            Attr::Static(s) if !s.contains(['"', '{', '}', '\n', '\\']) => format!("{name}=\"{s}\""),
            Attr::Static(s) => format!("{name}={{{}}}", lit(&Value::String(s.clone()))),
            Attr::On => name.to_string(),
            Attr::Dynamic(e) => format!("{name}={{{}}}", expr(e)),
        }
    }

    fn use_attr(name: &str, v: &Value) -> String {
        match v {
            Value::Bool(true) => name.to_string(),
            Value::String(s) if !s.contains(['"', '\n', '{', '}', '\\']) => format!("{name}=\"{s}\""),
            other => format!("{name}={{{}}}", lit(other)),
        }
    }

    fn items(&self, items: &[Item], d: usize) -> Vec<String> {
        items.iter().flat_map(|i| self.item(i, d)).collect()
    }

    fn fragment(&self, items: &[Item], d: usize) -> String {
        let lines = self.items(items, d + 1);
        format!("<>\n{}\n{}</>", lines.join("\n"), pad(d))
    }

    fn item(&self, item: &Item, d: usize) -> Vec<String> {
        let p = pad(d);
        match item {
            Item::Todo(t) => vec![format!("{p}{{/* TODO: {t} */}}")],
            Item::Note(t) => vec![format!("{p}{{/* {t} */}}")],
            Item::Text(t) => vec![format!("{p}{}", self.text(t))],
            Item::If(prop, inner) => {
                let mut out = vec![format!("{p}{{{prop} && (")];
                out.push(format!("{}{}", pad(d + 1), self.fragment(inner, d + 1)));
                out.push(format!("{p})}}"));
                out
            }
            Item::Slot(prop, fallback) => {
                if fallback.is_empty() {
                    return vec![format!("{p}{{{prop}}}")];
                }
                let mut out = vec![format!("{p}{{{prop} ?? (")];
                out.push(format!("{}{}", pad(d + 1), self.fragment(fallback, d + 1)));
                out.push(format!("{p})}}"));
                out
            }
            Item::Use(u) => self.use_(u, d),
            Item::El(e) => self.el(e, d),
        }
    }

    fn text(&self, t: &Text) -> String {
        match t {
            Text::Static(s) if plain_text(s) && !s.contains(['{', '}', '<', '>', '&']) => s.clone(),
            Text::Static(s) => format!("{{{}}}", lit(&Value::String(s.clone()))),
            Text::Prop(p) => format!("{{{p}}}"),
            Text::ByState { var, cases, default } => format!("{{{}}}", by_state(var, cases, default)),
        }
    }

    fn el(&self, e: &El, d: usize) -> Vec<String> {
        let p = pad(d);
        let mut attrs = vec![format!("className=\"{}\"", e.class)];
        attrs.extend(e.attrs.iter().map(|(n, a)| Self::attr(n, a)));
        for (ev, actions) in group(&e.on) {
            let body: Vec<String> = actions.iter().map(|a| format!("{}((v) => {})", setter(&a.var), typed_table(a))).collect();
            let body = if body.len() == 1 { body[0].clone() } else { format!("{{ {}; }}", body.join("; ")) };
            attrs.push(format!("{}={{() => {body}}}", ev.react()));
        }
        let open = format!("{} {}", e.tag, attrs.join(" "));
        if e.children.is_empty() {
            return vec![format!("{p}<{open} />")];
        }
        if let [Item::Text(t)] = e.children.as_slice() {
            return vec![format!("{p}<{open}>{}</{}>", self.text(t), e.tag)];
        }
        let mut out = vec![format!("{p}<{open}>")];
        out.extend(self.items(&e.children, d + 1));
        out.push(format!("{p}</{}>", e.tag));
        out
    }

    fn use_(&self, u: &Use, d: usize) -> Vec<String> {
        let p = pad(d);
        let mut attrs: Vec<String> = u.attrs.iter().map(|(n, v)| Self::use_attr(n, v)).collect();
        for (name, items) in &u.slots {
            attrs.push(format!("{name}={{{}}}", self.fragment(items, d)));
        }
        let open = if attrs.is_empty() { u.tag.clone() } else { format!("{} {}", u.tag, attrs.join(" ")) };
        if u.children.is_empty() {
            return vec![format!("{p}<{open} />")];
        }
        let mut out = vec![format!("{p}<{open}>")];
        out.extend(self.items(&u.children, d + 1));
        out.push(format!("{p}</{}>", u.tag));
        out
    }

    fn files(&self) -> Vec<File> {
        let u = self.unit;
        let css_name = format!("{}.css", u.class);
        let mut out = Vec::new();
        let nodes = u.props.iter().any(|p| matches!(p.kind, PropKind::Node) || p.name == "children");
        if nodes {
            out.push("import type { ReactNode } from 'react';".to_string());
        }
        if !u.vars.is_empty() {
            out.push("import { useState } from 'react';".to_string());
        }
        out.extend(import_lines(u));
        if !u.tokens.is_empty() {
            out.push("import './tokens.css';".into());
        }
        out.push(format!("import './{css_name}';"));
        out.push(String::new());
        out.extend(header(u, "//"));
        let mut params = String::new();
        if !u.props.is_empty() {
            out.push(format!("export type {}Props = {{", u.name));
            for p in &u.props {
                let ty = match &p.kind {
                    PropKind::Enum(v) => union(v),
                    PropKind::Bool => "boolean".into(),
                    PropKind::Text if p.name == "children" => "ReactNode".into(),
                    PropKind::Text => "string".into(),
                    PropKind::Node => "ReactNode".into(),
                };
                out.push(format!("  /** 디자인 속성 \"{}\" */", p.design.replace("*/", "* /")));
                out.push(format!("  {}?: {ty};", p.name));
            }
            out.push("};".into());
            out.push(String::new());
            let parts: Vec<String> =
                u.props.iter().map(|p| if p.default.is_null() { p.name.clone() } else { format!("{} = {}", p.name, lit(&p.default)) }).collect();
            params = format!("{{ {} }}: {}Props", parts.join(", "), u.name);
        }
        out.push(format!("export function {}({params}) {{", u.name));
        for v in &u.vars {
            let init = v.from_prop.clone().unwrap_or_else(|| lit(&v.init));
            out.push(format!("  const [{}, {}] = useState({init});", v.name, setter(&v.name)));
        }
        out.push("  return (".into());
        let roots: Vec<&Item> = u.root.iter().collect();
        if roots.len() == 1 {
            out.extend(self.item(roots[0], 2));
        } else {
            out.push("    <>".into());
            out.extend(self.items(&u.root, 3));
            out.push("    </>".into());
        }
        out.push("  );".into());
        out.push("}".into());
        let mut files = vec![File { path: format!("{}.tsx", u.name), text: out.join("\n") + "\n" }, File { path: css_name, text: sheet_text(u) }];
        if !u.tokens.is_empty() {
            files.push(File { path: "tokens.css".into(), text: u.tokens.clone() });
        }
        files
    }
}

pub fn react(unit: &Unit) -> Vec<File> {
    React { unit }.files()
}

// ---------------------------------------------------------------- Vue

struct Vue<'u> {
    unit: &'u Unit,
}

impl Vue<'_> {
    fn attr(name: &str, a: &Attr) -> String {
        match a {
            Attr::Static(s) => format!("{name}=\"{}\"", esc_attr(s)),
            Attr::On => name.to_string(),
            Attr::Dynamic(e) => format!(":{name}=\"{}\"", expr(e)),
        }
    }

    fn text(t: &Text) -> String {
        match t {
            Text::Static(s) if plain_text(s) && !s.contains("{{") && !s.contains("}}") => esc_attr(s).replace('>', "&gt;"),
            Text::Static(s) => format!("{{{{ {} }}}}", lit(&Value::String(s.clone()))),
            Text::Prop(p) => format!("{{{{ {p} }}}}"),
            Text::ByState { var, cases, default } => format!("{{{{ {} }}}}", by_state(var, cases, default)),
        }
    }

    fn items(&self, items: &[Item], d: usize) -> Vec<String> {
        items.iter().flat_map(|i| self.item(i, d)).collect()
    }

    fn item(&self, item: &Item, d: usize) -> Vec<String> {
        let p = pad(d);
        match item {
            Item::Todo(t) => vec![format!("{p}<!-- TODO: {} -->", t.replace("--", "- -"))],
            Item::Note(t) => vec![format!("{p}<!-- {} -->", t.replace("--", "- -"))],
            Item::Text(Text::Prop(c)) if c == "children" => vec![format!("{p}{}", self.children_slot())],
            Item::Text(t) => vec![format!("{p}{}", Self::text(t))],
            Item::If(prop, inner) => {
                let mut out = vec![format!("{p}<template v-if=\"{prop}\">")];
                out.extend(self.items(inner, d + 1));
                out.push(format!("{p}</template>"));
                out
            }
            Item::Slot(prop, fallback) => {
                let open = if prop == "children" { "<slot>".to_string() } else { format!("<slot name=\"{prop}\">") };
                if fallback.is_empty() {
                    return vec![format!("{p}{}", open.replace('>', " />"))];
                }
                let mut out = vec![format!("{p}{open}")];
                out.extend(self.items(fallback, d + 1));
                out.push(format!("{p}</slot>"));
                out
            }
            Item::Use(u) => {
                let mut attrs: Vec<String> = Vec::new();
                for (n, v) in &u.attrs {
                    attrs.push(match v {
                        Value::String(s) => format!("{n}=\"{}\"", esc_attr(s)),
                        other => format!(":{n}=\"{}\"", lit(other)),
                    });
                }
                let open = if attrs.is_empty() { u.tag.clone() } else { format!("{} {}", u.tag, attrs.join(" ")) };
                if u.children.is_empty() && u.slots.is_empty() {
                    return vec![format!("{p}<{open} />")];
                }
                let mut out = vec![format!("{p}<{open}>")];
                for (name, items) in &u.slots {
                    out.push(format!("{}<template #{name}>", pad(d + 1)));
                    out.extend(self.items(items, d + 2));
                    out.push(format!("{}</template>", pad(d + 1)));
                }
                out.extend(self.items(&u.children, d + 1));
                out.push(format!("{p}</{}>", u.tag));
                out
            }
            Item::El(e) => {
                let mut attrs = vec![format!("class=\"{}\"", e.class)];
                attrs.extend(e.attrs.iter().map(|(n, a)| Self::attr(n, a)));
                for (ev, actions) in group(&e.on) {
                    let body: Vec<String> = actions.iter().map(|a| format!("{} = {}", a.var, var_table(a))).collect();
                    attrs.push(format!("@{}=\"{}\"", ev.dom(), body.join("; ")));
                }
                let open = format!("{} {}", e.tag, attrs.join(" "));
                if e.children.is_empty() {
                    return vec![format!("{p}<{open} />")];
                }
                if let [Item::Text(t)] = e.children.as_slice() {
                    let inner = match t {
                        Text::Prop(c) if c == "children" => self.children_slot(),
                        t => Self::text(t),
                    };
                    return vec![format!("{p}<{open}>{inner}</{}>", e.tag)];
                }
                let mut out = vec![format!("{p}<{open}>")];
                out.extend(self.items(&e.children, d + 1));
                out.push(format!("{p}</{}>", e.tag));
                out
            }
        }
    }

    /// Text children are Vue's default slot, with the design's text as fallback.
    fn children_slot(&self) -> String {
        let default = self.unit.props.iter().find(|p| p.name == "children").map(|p| js::string(Some(&p.default))).unwrap_or_default();
        format!("<slot>{}</slot>", Self::text(&Text::Static(default)))
    }

    fn files(&self) -> Vec<File> {
        let u = self.unit;
        let mut out = vec!["<script setup lang=\"ts\">".to_string()];
        if !u.vars.is_empty() {
            out.push("import { ref } from 'vue';".into());
        }
        out.extend(import_lines(u));
        if !u.tokens.is_empty() {
            out.push("import './tokens.css';".into());
        }
        out.extend(header(u, "//"));
        let props: Vec<_> = u.props.iter().filter(|p| !matches!(p.kind, PropKind::Node) && p.name != "children").collect();
        if !props.is_empty() {
            let types: Vec<String> = props
                .iter()
                .map(|p| {
                    let ty = match &p.kind {
                        PropKind::Enum(v) => union(v),
                        PropKind::Bool => "boolean".into(),
                        _ => "string".into(),
                    };
                    format!("  {}?: {ty};", p.name)
                })
                .collect();
            let defaults: Vec<String> = props.iter().filter(|p| !p.default.is_null()).map(|p| format!("  {}: {},", p.name, lit(&p.default))).collect();
            let uses_props = u.vars.iter().any(|v| v.from_prop.is_some());
            out.push(format!("{}withDefaults(", if uses_props { "const props = " } else { "" }));
            out.push("  defineProps<{".into());
            out.extend(types.iter().map(|t| format!("  {t}")));
            out.push("  }>(),".into());
            out.push("  {".into());
            out.extend(defaults.iter().map(|t| format!("  {t}")));
            out.push("  },".into());
            out.push(");".into());
        }
        for v in &u.vars {
            let init = v.from_prop.as_ref().map(|p| format!("props.{p}")).unwrap_or_else(|| lit(&v.init));
            out.push(format!("const {} = ref({init});", v.name));
        }
        out.push("</script>".into());
        out.push(String::new());
        out.push("<template>".into());
        out.extend(self.items(&u.root, 1));
        out.push("</template>".into());
        out.push(String::new());
        out.push("<style>".into());
        out.push(sheet_text(u).trim_end().to_string());
        out.push("</style>".into());
        let mut files = vec![File { path: format!("{}.vue", u.name), text: out.join("\n") + "\n" }];
        if !u.tokens.is_empty() {
            files.push(File { path: "tokens.css".into(), text: u.tokens.clone() });
        }
        files
    }
}

pub fn vue(unit: &Unit) -> Vec<File> {
    Vue { unit }.files()
}

// ---------------------------------------------------------------- Svelte

struct Svelte<'u> {
    unit: &'u Unit,
}

fn esc_svelte(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('{', "&#123;").replace('}', "&#125;").replace('"', "&quot;")
}

impl Svelte<'_> {
    fn attr(name: &str, a: &Attr) -> String {
        match a {
            Attr::Static(s) => format!("{name}=\"{}\"", esc_svelte(s)),
            Attr::On => name.to_string(),
            Attr::Dynamic(e) => format!("{name}={{{}}}", expr(e)),
        }
    }

    fn text(t: &Text) -> String {
        match t {
            Text::Static(s) if plain_text(s) => esc_svelte(s),
            Text::Static(s) => format!("{{{}}}", lit(&Value::String(s.clone()))),
            Text::Prop(p) => format!("{{{p}}}"),
            Text::ByState { var, cases, default } => format!("{{{}}}", by_state(var, cases, default)),
        }
    }

    fn items(&self, items: &[Item], d: usize) -> Vec<String> {
        items.iter().flat_map(|i| self.item(i, d)).collect()
    }

    fn item(&self, item: &Item, d: usize) -> Vec<String> {
        let p = pad(d);
        match item {
            Item::Todo(t) => vec![format!("{p}<!-- TODO: {} -->", t.replace("--", "- -"))],
            Item::Note(t) => vec![format!("{p}<!-- {} -->", t.replace("--", "- -"))],
            Item::Text(Text::Prop(prop)) if self.is_snippet(prop) => {
                vec![format!("{p}{{#if typeof {prop} === 'string'}}{{{prop}}}{{:else}}{{@render {prop}?.()}}{{/if}}")]
            }
            Item::Text(t) => vec![format!("{p}{}", Self::text(t))],
            Item::If(prop, inner) => {
                let mut out = vec![format!("{p}{{#if {prop}}}")];
                out.extend(self.items(inner, d + 1));
                out.push(format!("{p}{{/if}}"));
                out
            }
            Item::Slot(prop, fallback) => {
                if fallback.is_empty() {
                    return vec![format!("{p}{{@render {prop}?.()}}")];
                }
                let mut out = vec![format!("{p}{{#if {prop}}}"), format!("{}{{@render {prop}()}}", pad(d + 1)), format!("{p}{{:else}}")];
                out.extend(self.items(fallback, d + 1));
                out.push(format!("{p}{{/if}}"));
                out
            }
            Item::Use(u) => {
                let mut attrs: Vec<String> = Vec::new();
                for (n, v) in &u.attrs {
                    attrs.push(match v {
                        Value::String(s) if !s.contains(['{', '}', '"']) => format!("{n}=\"{}\"", esc_svelte(s)),
                        other => format!("{n}={{{}}}", lit(other)),
                    });
                }
                let open = if attrs.is_empty() { u.tag.clone() } else { format!("{} {}", u.tag, attrs.join(" ")) };
                if u.children.is_empty() && u.slots.is_empty() {
                    return vec![format!("{p}<{open} />")];
                }
                let mut out = vec![format!("{p}<{open}>")];
                for (name, items) in &u.slots {
                    out.push(format!("{}{{#snippet {name}()}}", pad(d + 1)));
                    out.extend(self.items(items, d + 2));
                    out.push(format!("{}{{/snippet}}", pad(d + 1)));
                }
                out.extend(self.items(&u.children, d + 1));
                out.push(format!("{p}</{}>", u.tag));
                out
            }
            Item::El(e) => {
                let mut attrs = vec![format!("class=\"{}\"", e.class)];
                attrs.extend(e.attrs.iter().map(|(n, a)| Self::attr(n, a)));
                for (ev, actions) in group(&e.on) {
                    let body: Vec<String> = actions.iter().map(|a| format!("{} = {}", a.var, var_table(a))).collect();
                    attrs.push(format!("on{}={{() => {{ {}; }}}}", ev.dom(), body.join("; ")));
                }
                let open = format!("{} {}", e.tag, attrs.join(" "));
                if e.children.is_empty() {
                    let void = ["img", "input", "br", "hr"].contains(&e.tag.as_str());
                    return vec![if void { format!("{p}<{open} />") } else { format!("{p}<{open}></{}>", e.tag) }];
                }
                if let [Item::Text(t)] = e.children.as_slice() {
                    if !matches!(t, Text::Prop(prop) if self.is_snippet(prop)) {
                        return vec![format!("{p}<{open}>{}</{}>", Self::text(t), e.tag)];
                    }
                }
                let mut out = vec![format!("{p}<{open}>")];
                out.extend(self.items(&e.children, d + 1));
                out.push(format!("{p}</{}>", e.tag));
                out
            }
        }
    }

    /// `children` is always a snippet in Svelte 5; a text `children` prop takes a string too.
    fn is_snippet(&self, prop: &str) -> bool {
        prop == "children"
    }

    fn files(&self) -> Vec<File> {
        let u = self.unit;
        let mut out = vec!["<script lang=\"ts\">".to_string()];
        let snippets = u.props.iter().any(|p| matches!(p.kind, PropKind::Node) || p.name == "children");
        if snippets {
            out.push("  import type { Snippet } from 'svelte';".into());
        }
        out.extend(import_lines(u).into_iter().map(|l| format!("  {l}")));
        if !u.tokens.is_empty() {
            out.push("  import './tokens.css';".into());
        }
        out.extend(header(u, "  //"));
        if !u.props.is_empty() {
            out.push("  type Props = {".into());
            for p in &u.props {
                let ty = match &p.kind {
                    PropKind::Enum(v) => union(v),
                    PropKind::Bool => "boolean".into(),
                    PropKind::Text if p.name == "children" => "Snippet | string".into(),
                    PropKind::Text => "string".into(),
                    PropKind::Node => "Snippet".into(),
                };
                out.push(format!("    {}?: {ty};", p.name));
            }
            out.push("  };".into());
            let parts: Vec<String> = u
                .props
                .iter()
                .map(|p| {
                    let name = if RUNES.contains(&p.name.as_str()) { format!("{0}: {0}Value", p.name) } else { p.name.clone() };
                    if p.default.is_null() {
                        name
                    } else {
                        format!("{name} = {}", lit(&p.default))
                    }
                })
                .collect();
            out.push(format!("  let {{ {} }}: Props = $props();", parts.join(", ")));
        }
        for v in &u.vars {
            let init = v.from_prop.clone().unwrap_or_else(|| lit(&v.init));
            // A state variable starts from the prop's first value; later changes come from the events.
            if v.from_prop.is_some() {
                out.push("  // svelte-ignore state_referenced_locally".into());
            }
            out.push(format!("  let {} = $state({init});", v.name));
        }
        out.push("</script>".into());
        out.push(String::new());
        out.extend(self.items(&u.root, 0));
        out.push(String::new());
        out.push("<style>".into());
        out.push(sheet_text(u).trim_end().to_string());
        out.push("</style>".into());
        let mut files = vec![File { path: format!("{}.svelte", u.name), text: out.join("\n") + "\n" }];
        if !u.tokens.is_empty() {
            files.push(File { path: "tokens.css".into(), text: u.tokens.clone() });
        }
        files
    }
}

/// Svelte reads `$name` as a store when `name` is a variable, so a prop named like a rune
/// (`state`, `props`, …) gets another local name.
const RUNES: [&str; 7] = ["state", "derived", "effect", "props", "bindable", "inspect", "host"];

fn rename_items(items: &mut [Item], from: &str, to: &str) {
    let fix = |n: &mut String| {
        if n == from {
            *n = to.to_string();
        }
    };
    for item in items {
        match item {
            Item::El(e) => {
                for (_, a) in e.attrs.iter_mut() {
                    if let Attr::Dynamic(Expr::Prop(p) | Expr::Var(p) | Expr::Is(p, _)) = a {
                        fix(p);
                    }
                }
                rename_items(&mut e.children, from, to);
            }
            Item::Text(Text::Prop(p)) => fix(p),
            Item::If(p, inner) | Item::Slot(p, inner) => {
                fix(p);
                rename_items(inner, from, to);
            }
            Item::Use(u) => {
                for (_, list) in u.slots.iter_mut() {
                    rename_items(list, from, to);
                }
                rename_items(&mut u.children, from, to);
            }
            _ => {}
        }
    }
}

pub fn svelte(unit: &Unit) -> Vec<File> {
    let mut u = unit.clone();
    for p in unit.props.iter().filter(|p| RUNES.contains(&p.name.as_str())) {
        let local = format!("{}Value", p.name);
        rename_items(&mut u.root, &p.name, &local);
        for v in u.vars.iter_mut() {
            if v.from_prop.as_deref() == Some(p.name.as_str()) {
                v.from_prop = Some(local.clone());
            }
        }
    }
    Svelte { unit: &u }.files()
}

// ---------------------------------------------------------------- HTML

/// A text element that changes with a state variable: class, variable, texts by value, default.
type StateText = (String, String, Vec<(Value, String)>, String);
/// An element with a state variable: class, variable, events.
type StateEl = (String, String, Vec<(Event, Action)>);

#[derive(Default)]
struct Html {
    /// Text elements that change with a state variable: (class, var, cases, default).
    texts: Vec<StateText>,
    /// Elements with a state variable and their events: (class, var, events).
    states: Vec<StateEl>,
    /// Custom element mode: boolean props mark the layers they show.
    custom: bool,
}

impl Html {
    fn text(t: &Text, custom: bool, default: Option<&str>) -> String {
        match t {
            Text::Static(s) => js::escape_html(s),
            Text::Prop(p) if custom => {
                let slot = if p == "children" { "<slot>".to_string() } else { format!("<slot name=\"{}\">", kebab(p)) };
                format!("{slot}{}</slot>", js::escape_html(default.unwrap_or_default()))
            }
            Text::Prop(p) => p.clone(),
            Text::ByState { default, .. } => js::escape_html(default),
        }
    }

    fn items(&mut self, items: &[Item], d: usize, unit: &Unit, mark: Option<&str>) -> Vec<String> {
        items.iter().flat_map(|i| self.item(i, d, unit, mark)).collect()
    }

    fn item(&mut self, item: &Item, d: usize, unit: &Unit, mark: Option<&str>) -> Vec<String> {
        let p = pad(d);
        match item {
            Item::Todo(t) => vec![format!("{p}<!-- TODO: {} -->", t.replace("--", "- -"))],
            Item::Note(t) => vec![format!("{p}<!-- {} -->", t.replace("--", "- -"))],
            Item::Text(t) => vec![format!("{p}{}", Self::text(t, self.custom, None))],
            Item::If(prop, inner) => {
                let m = kebab(prop);
                self.items(inner, d, unit, Some(&m))
            }
            Item::Slot(prop, fallback) => {
                let open = if prop == "children" { "<slot>".to_string() } else { format!("<slot name=\"{}\">", kebab(prop)) };
                let mut out = vec![format!("{p}{open}")];
                out.extend(self.items(fallback, d + 1, unit, None));
                out.push(format!("{p}</slot>"));
                out
            }
            Item::Use(u) => {
                // Plain HTML draws connected components; a use only comes from a custom element's own layers.
                vec![format!("{p}<!-- {} -->", u.tag)]
            }
            Item::El(e) => {
                let mut attrs = vec![format!("class=\"{}\"", e.class)];
                if let Some(m) = mark {
                    attrs.push(format!("data-if=\"{m}\""));
                }
                for (n, a) in &e.attrs {
                    match a {
                        Attr::Static(s) => attrs.push(format!("{n}=\"{}\"", esc_attr(s))),
                        Attr::On => attrs.push(n.clone()),
                        Attr::Dynamic(Expr::Var(v)) => {
                            let init = unit.vars.iter().find(|x| &x.name == v).map(|x| js::string(Some(&x.init))).unwrap_or_default();
                            attrs.push(format!("{n}=\"{}\"", esc_attr(&init)));
                        }
                        Attr::Dynamic(_) => {}
                    }
                }
                if let Some(Attr::Dynamic(Expr::Var(v))) = e.attrs.iter().find(|(n, _)| n == "data-v").map(|(_, a)| a) {
                    self.states.push((e.class.clone(), v.clone(), e.on.clone()));
                }
                if let Some(Item::Text(Text::ByState { var, cases, default })) = e.children.first() {
                    self.texts.push((e.class.clone(), var.clone(), cases.clone(), default.clone()));
                }
                let open = format!("{} {}", e.tag, attrs.join(" "));
                if e.tag == "img" {
                    return vec![format!("{p}<{open}>")];
                }
                let default = unit.props.iter().map(|x| (x.name.clone(), js::string(Some(&x.default)))).collect::<Vec<_>>();
                if let [Item::Text(t)] = e.children.as_slice() {
                    let def = if let Text::Prop(name) = t { default.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()) } else { None };
                    return vec![format!("{p}<{open}>{}</{}>", Self::text(t, self.custom, def), e.tag)];
                }
                let mut out = vec![format!("{p}<{open}>")];
                out.extend(self.items(&e.children, d + 1, unit, None));
                out.push(format!("{p}</{}>", e.tag));
                out
            }
        }
    }

    /// The script that plays the state variables of a page.
    fn script(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (cls, var, on) in &self.states {
            out.push("(() => {".into());
            out.push(format!("  const el = document.querySelector('.{cls}');"));
            out.push(format!("  let {var} = 0;"));
            out.push(format!("  const set = (n) => {{ {var} = n; el.dataset.v = String(n);"));
            for (tcls, tvar, cases, default) in self.texts.iter().filter(|t| &t.1 == var) {
                let _ = tvar;
                out.push(format!("    document.querySelector('.{tcls}').textContent = {};", by_state(var, cases, default)));
            }
            out.push("  };".into());
            for (ev, actions) in group(on) {
                for a in &actions {
                    out.push(format!("  el.addEventListener('{}', () => set({}));", ev.dom(), table(a, var)));
                }
            }
            out.push("})();".into());
        }
        out
    }
}

/// Plain HTML: a page with its CSS file, or a custom element (Web Component) for a component.
pub fn html(unit: &Unit, component: bool) -> Vec<File> {
    if component {
        return custom_element(unit);
    }
    let mut h = Html::default();
    let body = h.items(&unit.root, 1, unit, None);
    let script = h.script();
    let mut out = vec![
        "<!doctype html>".to_string(),
        "<html lang=\"ko\">".into(),
        "<head>".into(),
        "  <meta charset=\"utf-8\">".into(),
        "  <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">".into(),
        format!("  <title>{}</title>", js::escape_html(&unit.name)),
    ];
    if !unit.tokens.is_empty() {
        out.push("  <link rel=\"stylesheet\" href=\"tokens.css\">".into());
    }
    out.push(format!("  <link rel=\"stylesheet\" href=\"{}.css\">", unit.class));
    out.push("  <style>body{margin:0;font-family:Inter,system-ui,sans-serif}</style>".into());
    out.push("</head>".into());
    out.push("<body>".into());
    out.extend(header(unit, "").into_iter().map(|l| format!("  <!--{l} -->")));
    out.extend(body);
    if !script.is_empty() {
        out.push("  <script>".into());
        out.extend(script.into_iter().map(|l| format!("    {l}")));
        out.push("  </script>".into());
    }
    out.push("</body>".into());
    out.push("</html>".into());
    let mut files =
        vec![File { path: format!("{}.html", unit.class), text: out.join("\n") + "\n" }, File { path: format!("{}.css", unit.class), text: sheet_text(unit) }];
    if !unit.tokens.is_empty() {
        files.push(File { path: "tokens.css".into(), text: unit.tokens.clone() });
    }
    files
}

fn template_literal(s: &str) -> String {
    s.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${")
}

/// A custom element: shadow DOM with the component's CSS, variant props as attributes, text and
/// content props as slots, and a demo page that shows every variant.
fn custom_element(unit: &Unit) -> Vec<File> {
    let mut h = Html { custom: true, ..Default::default() };
    let markup = h.items(&unit.root, 0, unit, None);
    let tag = if unit.class.contains('-') { unit.class.clone() } else { format!("x-{}", unit.class) };
    let class_name = format!("{}Element", unit.name);
    let root = root_el(unit);
    let attr_of = |p: &str| kebab(p);
    let observed: Vec<String> =
        unit.props.iter().filter(|p| matches!(p.kind, PropKind::Enum(_) | PropKind::Bool)).map(|p| format!("'{}'", attr_of(&p.name))).collect();
    let mut out = header(unit, "//");
    out.push(format!("const css = `{}`;", template_literal(&sheet_text(unit))));
    out.push(format!("const html = `{}`;", template_literal(&markup.join("\n"))));
    out.push(String::new());
    out.push(format!("export class {class_name} extends HTMLElement {{"));
    out.push(format!("  static observedAttributes = [{}];", observed.join(", ")));
    out.push("  #state = {};".into());
    out.push(String::new());
    out.push("  constructor() {".into());
    out.push("    super();".into());
    out.push("    this.attachShadow({ mode: 'open' }).innerHTML = `<style>${css}</style>${html}`;".into());
    if let Some(r) = root {
        for (ev, actions) in group(&r.on) {
            out.push(format!("    this.shadowRoot.querySelector('.{}').addEventListener('{}', () => {{", r.class, ev.dom()));
            for a in &actions {
                out.push(format!("      {{ const cur = this.#value('{}'); this.#state.{} = {}; }}", a.var, a.var, table(a, "cur")));
            }
            out.push("      this.#sync();".into());
            out.push("    });".into());
        }
    }
    out.push("  }".into());
    out.push(String::new());
    out.push("  connectedCallback() {".into());
    out.push("    this.#sync();".into());
    out.push("  }".into());
    out.push(String::new());
    out.push("  attributeChangedCallback() {".into());
    out.push("    this.#state = {};".into());
    out.push("    this.#sync();".into());
    out.push("  }".into());
    out.push(String::new());
    out.push("  #value(name) {".into());
    out.push("    if (name in this.#state) return this.#state[name];".into());
    out.push("    switch (name) {".into());
    for p in &unit.props {
        let def = lit(&p.default);
        match p.kind {
            PropKind::Enum(_) => out.push(format!("      case '{}': return this.getAttribute('{}') ?? {def};", p.name, attr_of(&p.name))),
            PropKind::Bool => out.push(format!(
                "      case '{}': return this.hasAttribute('{}') ? this.getAttribute('{}') !== 'false' : {def};",
                p.name,
                attr_of(&p.name),
                attr_of(&p.name)
            )),
            _ => {}
        }
    }
    for v in &unit.vars {
        if let Some(from) = &v.from_prop {
            out.push(format!("      case '{}': return this.#value('{from}');", v.name));
        }
    }
    out.push("      default: return undefined;".into());
    out.push("    }".into());
    out.push("  }".into());
    out.push(String::new());
    out.push("  #sync() {".into());
    if let Some(r) = root {
        out.push(format!("    const root = this.shadowRoot.querySelector('.{}');", r.class));
        for (n, a) in &r.attrs {
            match a {
                Attr::Dynamic(Expr::Prop(p) | Expr::Var(p)) => out.push(format!("    root.setAttribute('{n}', String(this.#value('{p}')));")),
                Attr::Dynamic(Expr::Is(p, v)) => out.push(format!("    root.toggleAttribute('{n}', this.#value('{p}') === {});", lit(v))),
                _ => {}
            }
        }
    }
    for p in unit.props.iter().filter(|p| matches!(p.kind, PropKind::Bool)) {
        out.push(format!(
            "    this.shadowRoot.querySelectorAll('[data-if=\"{}\"]').forEach((e) => {{ e.style.display = this.#value('{}') ? '' : 'none'; }});",
            kebab(&p.name),
            p.name
        ));
    }
    out.push("  }".into());
    out.push("}".into());
    out.push(String::new());
    out.push(format!("customElements.define('{tag}', {class_name});"));
    let js_name = format!("{}.js", unit.class);
    let mut demo = vec![
        "<!doctype html>".to_string(),
        "<html lang=\"ko\">".into(),
        "<head>".into(),
        "  <meta charset=\"utf-8\">".into(),
        format!("  <title>{}</title>", js::escape_html(&unit.name)),
    ];
    if !unit.tokens.is_empty() {
        demo.push("  <link rel=\"stylesheet\" href=\"tokens.css\">".into());
    }
    demo.push(format!("  <script type=\"module\" src=\"./{js_name}\"></script>"));
    demo.push(
        "  <style>body{margin:0;padding:24px;font-family:Inter,system-ui,sans-serif;display:flex;flex-wrap:wrap;gap:16px;align-items:flex-start}</style>"
            .into(),
    );
    demo.push("</head>".into());
    demo.push("<body>".into());
    let examples = if unit.examples.is_empty() { vec![vec![]] } else { unit.examples.clone() };
    for ex in examples {
        let attrs: String = ex.iter().map(|(p, v)| format!(" {}=\"{}\"", attr_of(p), esc_attr(&js::string(Some(v))))).collect();
        demo.push(format!("  <{tag}{attrs}></{tag}>"));
    }
    demo.push("</body>".into());
    demo.push("</html>".into());
    let mut files = vec![File { path: js_name, text: out.join("\n") + "\n" }, File { path: format!("{}.html", unit.class), text: demo.join("\n") + "\n" }];
    if !unit.tokens.is_empty() {
        files.push(File { path: "tokens.css".into(), text: unit.tokens.clone() });
    }
    files
}
