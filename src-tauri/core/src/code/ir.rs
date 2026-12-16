//! A small framework-neutral component tree, in the spirit of Mitosis' JSON: the design is turned
//! into this once ([`super::build`]) and each framework writes it out in its own syntax
//! ([`super::emit`]). Styles live in a [`Sheet`] of CSS rules keyed by class names, so every
//! framework shares the same CSS file.

use serde_json::Value;

/// A value that changes at run time: a prop of the component or one of its state variables.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Prop(String),
    Var(String),
    /// `prop === value`.
    Is(String, Value),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Attr {
    Static(String),
    /// A boolean attribute that is always on (`disabled`).
    On,
    Dynamic(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Click,
    Enter,
    Leave,
    Down,
    Up,
}

impl Event {
    pub fn react(self) -> &'static str {
        match self {
            Event::Click => "onClick",
            Event::Enter => "onPointerEnter",
            Event::Leave => "onPointerLeave",
            Event::Down => "onPointerDown",
            Event::Up => "onPointerUp",
        }
    }
    /// The DOM event name (Vue `@…`, Svelte `on…`, `addEventListener`).
    pub fn dom(self) -> &'static str {
        match self {
            Event::Click => "click",
            Event::Enter => "pointerenter",
            Event::Leave => "pointerleave",
            Event::Down => "pointerdown",
            Event::Up => "pointerup",
        }
    }
}

/// `var = table[var] ?? var`: the next value of a state variable after an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub var: String,
    pub table: Vec<(Value, Value)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Static(String),
    /// A text prop, with the design's text as its default.
    Prop(String),
    /// Text that differs between the states of a variable.
    ByState {
        var: String,
        cases: Vec<(Value, String)>,
        default: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct El {
    pub tag: String,
    pub class: String,
    pub attrs: Vec<(String, Attr)>,
    pub on: Vec<(Event, Action)>,
    pub children: Vec<Item>,
}

/// An instance of a connected code component.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    pub tag: String,
    pub attrs: Vec<(String, Value)>,
    /// Named slots (React props, Vue `<template #…>`, Svelte snippets).
    pub slots: Vec<(String, Vec<Item>)>,
    pub children: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    El(El),
    Text(Text),
    /// Shown while a boolean prop is on.
    If(String, Vec<Item>),
    /// Content the user of the component passes (`prop`), else the design's own.
    Slot(String, Vec<Item>),
    Use(Use),
    Todo(String),
    Note(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropKind {
    Enum(Vec<Value>),
    Bool,
    Text,
    Node,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    /// The code name (camelCase); `children` for the content between the tags.
    pub name: String,
    pub kind: PropKind,
    pub default: Value,
    /// The design property it comes from.
    pub design: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub init: Value,
    /// Starts from this prop instead of `init`.
    pub from_prop: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub package: String,
    pub name: String,
    pub default: bool,
}

/// CSS rules (`selector{decls}`, as the exported site writes them) and media blocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub rules: Vec<String>,
    pub media: Vec<(String, Vec<String>)>,
}

impl Sheet {
    pub fn media_rule(&mut self, query: &str, rule: String) {
        match self.media.iter_mut().find(|(q, _)| q == query) {
            Some((_, list)) => list.push(rule),
            None => self.media.push((query.to_string(), vec![rule])),
        }
    }

    /// The whole sheet, one declaration per line.
    pub fn text(&self) -> String {
        let mut flat = self.rules.concat();
        for (q, rules) in &self.media {
            flat.push_str(&format!("@media {q}{{{}}}", rules.concat()));
        }
        pretty_css(&flat)
    }
}

/// One generated component or screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    /// PascalCase name of the component or screen function.
    pub name: String,
    /// The root's class, also the file's base name in kebab-case.
    pub class: String,
    pub props: Vec<Prop>,
    pub vars: Vec<Var>,
    pub root: Vec<Item>,
    pub imports: Vec<Import>,
    pub sheet: Sheet,
    /// The design values (`:root` and mode rules), when the code uses them.
    pub tokens: String,
    pub todos: usize,
    /// The variant combinations of a component, for a demo page (prop → value).
    pub examples: Vec<Vec<(String, Value)>>,
    /// What was left out (interactions without a code form), written as comments.
    pub notes: Vec<String>,
}

/// One file of generated code.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    pub text: String,
}

/// Minified CSS (`a{b:c;d:e}@media q{x{y:z}}`) written one declaration per line.
pub fn pretty_css(css: &str) -> String {
    let chars: Vec<char> = css.chars().collect();
    let mut out = String::new();
    let mut depth = 0usize;
    // For each open block: whether it holds declarations (not rules).
    let mut decl_block: Vec<bool> = Vec::new();
    let mut at_start = true;
    let mut seen_colon = false;
    let mut paren = 0usize;
    let mut quote: Option<char> = None;
    let pad = |d: usize| "  ".repeat(d);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                if at_start {
                    out.push_str(&pad(depth));
                    at_start = false;
                }
                out.push(c);
            }
            '(' => {
                paren += 1;
                if at_start {
                    out.push_str(&pad(depth));
                    at_start = false;
                }
                out.push(c);
            }
            ')' => {
                paren = paren.saturating_sub(1);
                out.push(c);
            }
            '{' if paren == 0 => {
                let next_open = chars[i + 1..].iter().position(|&x| x == '{');
                let next_close = chars[i + 1..].iter().position(|&x| x == '}');
                let holds_rules = matches!((next_open, next_close), (Some(o), Some(cl)) if o < cl);
                decl_block.push(!holds_rules);
                out.push_str(" {\n");
                depth += 1;
                at_start = true;
                seen_colon = false;
            }
            '}' if paren == 0 => {
                if !at_start {
                    out.push_str(";\n");
                }
                depth = depth.saturating_sub(1);
                decl_block.pop();
                out.push_str(&format!("{}}}\n", pad(depth)));
                if depth == 0 {
                    out.push('\n');
                }
                at_start = true;
                seen_colon = false;
            }
            ';' if paren == 0 && decl_block.last() == Some(&true) => {
                out.push_str(";\n");
                at_start = true;
                seen_colon = false;
            }
            ':' if paren == 0 && decl_block.last() == Some(&true) && !seen_colon => {
                out.push_str(": ");
                seen_colon = true;
            }
            ',' if paren == 0 && decl_block.last() != Some(&true) => {
                out.push_str(",\n");
                at_start = true;
            }
            _ => {
                if at_start {
                    out.push_str(&pad(depth));
                    at_start = false;
                }
                out.push(c);
            }
        }
        i += 1;
    }
    out.trim_end().to_string() + "\n"
}

/// `kebab-case` from letters and digits of a name (ASCII only); empty when it has none.
pub fn kebab(name: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && prev_lower {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        } else {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
            prev_lower = false;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n{out}")
    } else {
        out
    }
}

/// `camelCase` from a name (ASCII only); empty when it has no letters or digits.
pub fn camel(name: &str) -> String {
    let k = kebab(name);
    let mut out = String::new();
    let mut upper = false;
    for c in k.chars() {
        if c == '-' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

pub fn pascal(name: &str) -> String {
    let c = camel(name);
    let mut chars = c.chars();
    match chars.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// Words a prop or variable may not be called in the generated code.
pub const RESERVED: &[&str] = &[
    "key",
    "ref",
    "class",
    "className",
    "style",
    "props",
    "default",
    "new",
    "delete",
    "function",
    "var",
    "let",
    "const",
    "if",
    "else",
    "for",
    "while",
    "return",
    "switch",
    "case",
    "this",
    "import",
    "export",
    "in",
    "try",
    "catch",
    "finally",
    "throw",
    "typeof",
    "instanceof",
    "void",
    "with",
    "yield",
    "await",
    "enum",
    "extends",
    "super",
    "implements",
    "interface",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "do",
    "break",
    "continue",
    "debugger",
    "null",
    "true",
    "false",
    "undefined",
    "of",
    "as",
    "async",
    "type",
];

/// Picks names that are unique in one file.
#[derive(Default)]
pub struct Names(Vec<String>);

impl Names {
    pub fn take(&mut self, wanted: &str) -> String {
        let mut name = wanted.to_string();
        let mut n = 2;
        while self.0.contains(&name) || RESERVED.contains(&name.as_str()) {
            name = format!("{wanted}-{n}");
            if wanted.chars().all(|c| c.is_ascii_alphanumeric()) {
                name = format!("{wanted}{n}");
            }
            n += 1;
        }
        self.0.push(name.clone());
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(kebab("Show icon"), "show-icon");
        assert_eq!(kebab("HomeScreen 2"), "home-screen-2");
        assert_eq!(kebab("선택지"), "");
        assert_eq!(camel("Show icon"), "showIcon");
        assert_eq!(pascal("player card"), "PlayerCard");
        let mut n = Names::default();
        assert_eq!(n.take("label"), "label");
        assert_eq!(n.take("label"), "label2");
        assert_eq!(n.take("a-b"), "a-b");
        assert_eq!(n.take("a-b"), "a-b-2");
        assert_eq!(n.take("key"), "key2");
    }

    #[test]
    fn pretty() {
        let css = ".a{color:red;background:url(x;y)}.b:hover{opacity:.5}@media (max-width:389px){.a{width:100px}.b,.c{top:0}}";
        assert_eq!(
            pretty_css(css),
            ".a {\n  color: red;\n  background: url(x;y);\n}\n\n.b:hover {\n  opacity: .5;\n}\n\n@media (max-width:389px) {\n  .a {\n    width: 100px;\n  }\n  .b,\n  .c {\n    top: 0;\n  }\n}\n"
        );
    }
}
