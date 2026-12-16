//! Reading a code component's props from its source, without running a compiler: the props type of
//! a React function component (its parameter's type, `FC<…>`, or `forwardRef<…, Props>`), Vue's
//! `defineProps<…>()`, and Svelte 5's `$props()` (or Svelte 4's `export let`). Types are followed
//! through local `interface` and `type` declarations, `extends`, `&`, `Omit`, and `Partial`; a type
//! from elsewhere (such as `ButtonHTMLAttributes`) marks the props as open, since they may hold more
//! than this file shows. react-docgen and react-docgen-typescript do the same with a real parser.

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A union of string literals.
    Enum(Vec<String>),
    Bool,
    Str,
    Num,
    /// Content: ReactNode, Snippet, VNode, slots.
    Node,
    Func,
    Other,
}

impl Kind {
    pub fn label(&self) -> String {
        match self {
            Kind::Enum(v) => v.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(" | "),
            Kind::Bool => "boolean".into(),
            Kind::Str => "string".into(),
            Kind::Num => "number".into(),
            Kind::Node => "content".into(),
            Kind::Func => "function".into(),
            Kind::Other => "other".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodeProp {
    pub name: String,
    pub kind: Kind,
    pub required: bool,
    pub default: Option<String>,
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CodeComponent {
    pub name: String,
    pub props: Vec<CodeProp>,
    /// Types from other files the props take in: there may be more props than listed.
    pub open: Vec<String>,
}

impl CodeComponent {
    pub fn get(&self, name: &str) -> Option<&CodeProp> {
        self.props.iter().find(|p| p.name == name)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "component": self.name,
            "props": self.props.iter().map(|p| json!({ "name": p.name, "type": p.kind.label(), "required": p.required, "default": p.default })).collect::<Vec<_>>(),
            "open": self.open,
        })
    }
}

/// The source without comments; strings and template literals are kept.
pub fn strip_comments(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < c.len() {
        let ch = c[i];
        if let Some(q) = quote {
            out.push(ch);
            if ch == '\\' && i + 1 < c.len() {
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        if ch == '"' || ch == '\'' || ch == '`' {
            quote = Some(ch);
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// The text between the bracket at byte `open` and its partner (exclusive), and the partner's index.
fn balanced(s: &str, open: usize) -> Option<(&str, usize)> {
    let bytes = s.as_bytes();
    let (o, cl) = match bytes.get(open)? {
        b'{' => (b'{', b'}'),
        b'(' => (b'(', b')'),
        b'<' => (b'<', b'>'),
        b'[' => (b'[', b']'),
        _ => return None,
    };
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' || b == b'`' {
            quote = Some(b);
        } else if b == o {
            depth += 1;
        } else if b == cl && !(cl == b'>' && i > 0 && bytes[i - 1] == b'=') {
            depth -= 1;
            if depth == 0 {
                return Some((&s[open + 1..i], i));
            }
        }
        i += 1;
    }
    None
}

/// Splits at `sep` characters that are not inside brackets or strings.
fn split_top(s: &str, seps: &[char]) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q && chars.get(i.wrapping_sub(1)) != Some(&'\\') {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '{' | '(' | '[' => depth += 1,
            '<' => depth += 1,
            '>' if chars.get(i.wrapping_sub(1)) != Some(&'=') => depth -= 1,
            '}' | ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 && seps.contains(&c) {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Byte index of `word` as a whole word at or after `from`.
fn find_word(s: &str, word: &str, from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(i) = s[at..].find(word).map(|i| i + at) {
        let before = s[..i].chars().next_back();
        let after = s[i + word.len()..].chars().next();
        if !before.is_some_and(is_ident_char) && !after.is_some_and(is_ident_char) {
            return Some(i);
        }
        at = i + word.len();
    }
    None
}

fn skip_ws(s: &str, mut i: usize) -> usize {
    while s[i..].starts_with(|c: char| c.is_whitespace()) {
        i += s[i..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    i
}

struct Types<'s> {
    src: &'s str,
}

/// A prop being built: its name, whether it is optional, and its type text.
fn member(text: &str) -> Option<(String, bool, String)> {
    let t = text.trim().trim_start_matches("readonly ").trim();
    let (name, rest) = if let Some(q) = t.strip_prefix(['"', '\'']) {
        let end = q.find(['"', '\''])?;
        (q[..end].to_string(), &q[end + 1..])
    } else {
        let end = t.find(|c: char| !(is_ident_char(c) || c == '-')).unwrap_or(t.len());
        if end == 0 {
            return None;
        }
        (t[..end].to_string(), &t[end..])
    };
    let rest = rest.trim_start();
    let (optional, rest) = match rest.strip_prefix('?') {
        Some(r) => (true, r.trim_start()),
        None => (false, rest),
    };
    if let Some(ty) = rest.strip_prefix(':') {
        return Some((name, optional, ty.trim().to_string()));
    }
    if rest.starts_with('(') || rest.starts_with('<') {
        return Some((name, optional, "() => void".into()));
    }
    None
}

impl Types<'_> {
    /// The props in a type: a literal, a name declared in the file, or an intersection of those.
    fn props(&self, ty: &str, depth: usize, out: &mut CodeComponent) {
        if depth > 8 {
            return;
        }
        for part in split_top(ty, &['&']) {
            let part = part.trim();
            if part.starts_with('{') {
                if let Some((body, _)) = balanced(part, 0) {
                    self.members(body, out);
                }
                continue;
            }
            let (name, args) = match part.find('<') {
                Some(i) => (part[..i].trim(), balanced(part, i).map(|(a, _)| a).unwrap_or("")),
                None => (part, ""),
            };
            let short = name.rsplit('.').next().unwrap_or(name);
            match short {
                "Omit" | "Partial" | "Readonly" | "Required" | "Pick" => {
                    let a = split_top(args, &[',']);
                    let mut inner = CodeComponent::default();
                    if let Some(first) = a.first() {
                        self.props(first, depth + 1, &mut inner);
                    }
                    let keys: Vec<String> =
                        a.get(1).map(|k| split_top(k, &['|']).iter().map(|x| x.trim_matches(['\'', '"', ' ']).to_string()).collect()).unwrap_or_default();
                    for mut p in inner.props {
                        if short == "Omit" && keys.contains(&p.name) || short == "Pick" && !keys.contains(&p.name) {
                            continue;
                        }
                        if short == "Partial" {
                            p.required = false;
                        }
                        if short == "Required" {
                            p.required = true;
                        }
                        out.props.retain(|x| x.name != p.name);
                        out.props.push(p);
                    }
                    out.open.extend(inner.open);
                }
                "PropsWithChildren" => {
                    if !args.is_empty() {
                        self.props(args, depth + 1, out);
                    }
                    if out.get("children").is_none() {
                        out.props.push(CodeProp { name: "children".into(), kind: Kind::Node, required: false, default: None, raw: "ReactNode".into() });
                    }
                }
                _ => match self.declared(short) {
                    Some(body) => self.props(&body, depth + 1, out),
                    None if !short.is_empty() => out.open.push(part.to_string()),
                    None => {}
                },
            }
        }
    }

    /// `interface Name … { … }` (with what it extends) or `type Name = …` in this file, as a type text.
    fn declared(&self, name: &str) -> Option<String> {
        let s = self.src;
        let mut at = 0;
        while let Some(i) = find_word(s, name, at) {
            at = i + name.len();
            let before = s[..i].trim_end();
            if before.ends_with("interface") {
                let open = s[at..].find('{')? + at;
                let head = &s[at..open];
                let (body, _) = balanced(s, open)?;
                let mut parts = vec![format!("{{{body}}}")];
                if let Some(ext) = head.split_once("extends").map(|(_, e)| e) {
                    parts.extend(split_top(ext, &[',']));
                }
                return Some(parts.join(" & "));
            }
            if before.ends_with("type") {
                let rest = &s[at..];
                let eq = rest.find('=')?;
                let start = at + eq + 1;
                let start = skip_ws(s, start);
                // The type ends at a `;` or a new declaration at depth 0.
                let tail = &s[start..];
                let mut depth = 0i32;
                let mut end = tail.len();
                let bytes = tail.as_bytes();
                let mut k = 0;
                while k < bytes.len() {
                    match bytes[k] {
                        b'{' | b'(' | b'[' | b'<' => depth += 1,
                        b'}' | b')' | b']' => depth -= 1,
                        b'>' if k == 0 || bytes[k - 1] != b'=' => depth -= 1,
                        b';' if depth <= 0 => {
                            end = k;
                            break;
                        }
                        b'\n' if depth <= 0 => {
                            let next = tail[k + 1..].trim_start();
                            if !(next.starts_with('|') || next.starts_with('&')) && !tail[..k].trim_end().ends_with(['|', '&', '=']) {
                                end = k;
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                return Some(tail[..end].trim().to_string());
            }
        }
        None
    }

    fn members(&self, body: &str, out: &mut CodeComponent) {
        let mut items: Vec<String> = Vec::new();
        for piece in split_top(body, &[';', ',', '\n']) {
            if member(&piece).is_some() || items.is_empty() {
                items.push(piece);
            } else if let Some(last) = items.last_mut() {
                last.push(' ');
                last.push_str(&piece);
            }
        }
        for item in items {
            if item.starts_with('[') {
                continue;
            }
            let Some((name, optional, ty)) = member(&item) else { continue };
            let kind = self.kind(&ty, 0);
            let undefined = split_top(&ty, &['|']).iter().any(|t| t == "undefined");
            out.props.retain(|p| p.name != name);
            out.props.push(CodeProp { name, kind, required: !optional && !undefined, default: None, raw: ty });
        }
    }

    fn kind(&self, ty: &str, depth: usize) -> Kind {
        let parts: Vec<String> = split_top(ty, &['|']).into_iter().filter(|p| p != "undefined" && p != "null").collect();
        if parts.is_empty() {
            return Kind::Other;
        }
        let literal = |p: &str| (p.starts_with('\'') && p.ends_with('\'') || p.starts_with('"') && p.ends_with('"')) && p.len() >= 2;
        if parts.iter().all(|p| literal(p)) {
            return Kind::Enum(parts.iter().map(|p| p[1..p.len() - 1].to_string()).collect());
        }
        if parts.iter().all(|p| p == "boolean" || p == "true" || p == "false") {
            return Kind::Bool;
        }
        let joined = parts.join("|");
        if ["ReactNode", "ReactElement", "JSX.Element", "Snippet", "VNode", "Slot", "ReactChild"].iter().any(|n| joined.contains(n)) {
            return Kind::Node;
        }
        if joined.contains("=>") || joined.starts_with("Function") || joined.contains("EventHandler") {
            return Kind::Func;
        }
        if parts.iter().all(|p| p == "string" || literal(p)) {
            return Kind::Str;
        }
        if parts.iter().all(|p| p == "number") {
            return Kind::Num;
        }
        if parts.len() == 1 && depth < 4 && parts[0].chars().all(is_ident_char) {
            if let Some(t) = self.declared(&parts[0]) {
                return self.kind(&t, depth + 1);
            }
        }
        Kind::Other
    }
}

/// Defaults written in a destructuring pattern: `{ size = 'md', disabled = false }`.
fn defaults(pattern: &str) -> Vec<(String, String)> {
    split_top(pattern, &[','])
        .into_iter()
        .filter_map(|p| {
            let (name, value) = p.split_once('=')?;
            let name = name.split(':').next()?.trim().trim_start_matches("...").to_string();
            Some((name, value.trim().trim_matches(['\'', '"']).to_string()))
        })
        .collect()
}

/// The type of a parameter list `({ a, b = 1 }: Props)` or `(props: Props)`, and its defaults.
fn param_type(params: &str) -> Option<(String, Vec<(String, String)>)> {
    let p = params.trim();
    let (pattern, rest) = if p.starts_with('{') {
        let (body, end) = balanced(p, 0)?;
        (body.to_string(), &p[end + 1..])
    } else {
        let end = p.find(|c: char| !is_ident_char(c)).unwrap_or(p.len());
        (String::new(), &p[end..])
    };
    let ty = rest.trim_start().strip_prefix(':')?;
    let ty = split_top(ty, &[',']).into_iter().next()?;
    Some((ty, defaults(&pattern)))
}

fn apply_defaults(out: &mut CodeComponent, defaults: &[(String, String)]) {
    for (name, value) in defaults {
        if let Some(p) = out.props.iter_mut().find(|p| &p.name == name) {
            p.default = Some(value.clone());
            p.required = false;
        }
    }
}

/// The part of a single-file component between `<script …>` and `</script>`, the setup script first.
fn script_of(src: &str) -> String {
    let mut best = String::new();
    let mut at = 0;
    while let Some(i) = src[at..].find("<script").map(|i| i + at) {
        let Some(open_end) = src[i..].find('>').map(|e| e + i + 1) else { break };
        let Some(close) = src[open_end..].find("</script>").map(|e| e + open_end) else { break };
        let body = &src[open_end..close];
        if src[i..open_end].contains("setup") || best.is_empty() {
            best = body.to_string();
        }
        at = close + 9;
    }
    best
}

/// Exported component names in a file (PascalCase functions and constants).
pub fn components_in(src: &str) -> Vec<String> {
    let s = strip_comments(src);
    let mut out = Vec::new();
    for key in ["function ", "const ", "class "] {
        let mut at = 0;
        while let Some(i) = s[at..].find(key).map(|i| i + at) {
            at = i + key.len();
            let name: String = s[at..].chars().take_while(|c| is_ident_char(*c)).collect();
            let exported = s[..i].trim_end().ends_with("export") || s[..i].trim_end().ends_with("default");
            if exported && name.starts_with(|c: char| c.is_ascii_uppercase()) && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

fn stem(path: &str) -> String {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.split('.').next().unwrap_or(file).to_string()
}

/// The props of the component `wanted` (or the file's main one) in a source file.
pub fn parse(src: &str, path: &str, wanted: Option<&str>) -> Result<CodeComponent, String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".vue") || lower.ends_with(".svelte") {
        let script = strip_comments(&script_of(src));
        let types = Types { src: &script };
        let mut out = CodeComponent { name: wanted.map(str::to_string).unwrap_or_else(|| stem(path)), ..Default::default() };
        if let Some(i) = script.find("defineProps<") {
            let (ty, _) = balanced(&script, i + "defineProps".len()).ok_or("defineProps<…>를 읽지 못했습니다")?;
            types.props(ty, 0, &mut out);
            if let Some(w) = script.find("withDefaults(") {
                if let Some(obj) = script[w..].find("}>(),").map(|k| k + w + 5) {
                    let start = skip_ws(&script, obj);
                    if let Some((body, _)) = balanced(&script, start) {
                        let d: Vec<(String, String)> = split_top(body, &[','])
                            .into_iter()
                            .filter_map(|p| p.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches(['\'', '"']).to_string())))
                            .collect();
                        apply_defaults(&mut out, &d);
                    }
                }
            }
            return Ok(out);
        }
        if let Some(i) = script.find("$props()") {
            let head = &script[..i];
            let let_at = head.rfind("let ").ok_or("$props()를 읽지 못했습니다")?;
            let decl = head[let_at + 4..].trim().trim_end_matches('=').trim();
            if let Some((ty, defs)) = param_type(decl) {
                types.props(&ty, 0, &mut out);
                apply_defaults(&mut out, &defs);
            }
            return Ok(out);
        }
        // Svelte 4: `export let name: Type = default;`
        let mut at = 0;
        while let Some(i) = script[at..].find("export let ").map(|i| i + at) {
            at = i + 11;
            let line_end = script[at..].find([';', '\n']).map(|e| e + at).unwrap_or(script.len());
            let decl = &script[at..line_end];
            let (head, default) = match decl.split_once('=') {
                Some((h, d)) => (h.trim(), Some(d.trim().trim_matches(['\'', '"']).to_string())),
                None => (decl.trim(), None),
            };
            let (name, ty) = head.split_once(':').map(|(n, t)| (n.trim(), t.trim())).unwrap_or((head, ""));
            let kind = if ty.is_empty() { Kind::Other } else { types.kind(ty, 0) };
            out.props.push(CodeProp { name: name.to_string(), kind, required: default.is_none(), default, raw: ty.to_string() });
        }
        if out.props.is_empty() {
            return Err(format!("{path}: defineProps나 $props()를 찾지 못했습니다"));
        }
        return Ok(out);
    }
    let s = strip_comments(src);
    let types = Types { src: &s };
    let names = components_in(&s);
    let file_stem = stem(path);
    let name = wanted
        .map(str::to_string)
        .or_else(|| names.iter().find(|n| **n == file_stem || n.eq_ignore_ascii_case(&file_stem)).cloned())
        .or_else(|| names.first().cloned())
        .ok_or_else(|| format!("{path}: 내보낸 컴포넌트를 찾지 못했습니다"))?;
    let mut out = CodeComponent { name: name.clone(), ..Default::default() };
    let mut at = 0;
    while let Some(i) = find_word(&s, &name, at) {
        at = i + name.len();
        let before = s[..i].trim_end();
        let after = skip_ws(&s, at);
        if before.ends_with("function") {
            let open = s[after..].find('(').map(|k| k + after).ok_or("매개변수를 찾지 못했습니다")?;
            let (params, _) = balanced(&s, open).ok_or("매개변수를 읽지 못했습니다")?;
            if let Some((ty, defs)) = param_type(params) {
                types.props(&ty, 0, &mut out);
                apply_defaults(&mut out, &defs);
            }
            return Ok(out);
        }
        if before.ends_with("const") || before.ends_with("let") {
            let rest = &s[after..];
            // `const Name: FC<Props> = …`
            if let Some(ann) = rest.strip_prefix(':') {
                let eq = ann.find('=').unwrap_or(ann.len());
                let ann = &ann[..eq];
                if let Some(lt) = ann.find('<') {
                    if let Some((args, _)) = balanced(ann, lt) {
                        if let Some(first) = split_top(args, &[',']).first() {
                            types.props(first, 0, &mut out);
                        }
                    }
                }
            }
            let eq = rest.find('=').map(|k| k + after + 1).ok_or("정의를 찾지 못했습니다")?;
            let body = &s[eq..];
            // `forwardRef<Ref, Props>(…)`
            if let Some(fr) = body.find("forwardRef<").filter(|k| *k < 40) {
                if let Some((args, _)) = balanced(body, fr + "forwardRef".len()) {
                    if let Some(second) = split_top(args, &[',']).get(1) {
                        types.props(second, 0, &mut out);
                    }
                }
            }
            if let Some(open) = body.find('(') {
                let open = if body[open + 1..].trim_start().starts_with('(') || body[..open].contains("forwardRef") || body[..open].contains("memo") {
                    body[open + 1..].find('(').map(|k| k + open + 1).unwrap_or(open)
                } else {
                    open
                };
                if let Some((params, _)) = balanced(body, open) {
                    if let Some((ty, defs)) = param_type(params) {
                        if out.props.is_empty() {
                            types.props(&ty, 0, &mut out);
                        }
                        apply_defaults(&mut out, &defs);
                    } else if let Some(pattern) = params.trim().strip_prefix('{').and_then(|_| balanced(params.trim(), 0)).map(|(b, _)| b) {
                        apply_defaults(&mut out, &defaults(pattern));
                    }
                }
            }
            return Ok(out);
        }
    }
    // A props type named after the component.
    if let Some(t) = types.declared(&format!("{name}Props")) {
        types.props(&t, 0, &mut out);
        return Ok(out);
    }
    Err(format!("{path}: {name}의 props 타입을 찾지 못했습니다"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUTTON: &str = r#"
import type { ReactNode, ButtonHTMLAttributes } from 'react';

/** Sizes */
export type ButtonSize = 'sm' | 'md' | 'lg';

interface BaseProps {
  /** Look */
  variant?:
    | 'primary'
    | 'secondary';
  disabled?: boolean;
}

export interface ButtonProps extends BaseProps, Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'type'> {
  size?: ButtonSize;
  children: ReactNode;
  icon?: ReactNode;
  'data-id'?: string;
  count: number;
  onPress?: (e: MouseEvent) => void;
}

export function Button({ size = 'md', variant = "primary", children, ...rest }: ButtonProps) {
  return <button>{children}</button>;
}
"#;

    #[test]
    fn react_function_component() {
        let c = parse(BUTTON, "src/Button.tsx", None).unwrap();
        assert_eq!(c.name, "Button");
        let get = |n: &str| c.get(n).unwrap_or_else(|| panic!("{n}: {c:?}"));
        assert_eq!(get("size").kind, Kind::Enum(vec!["sm".into(), "md".into(), "lg".into()]));
        assert_eq!(get("size").default.as_deref(), Some("md"));
        assert_eq!(get("variant").kind, Kind::Enum(vec!["primary".into(), "secondary".into()]));
        assert!(!get("variant").required);
        assert_eq!(get("disabled").kind, Kind::Bool);
        assert_eq!(get("children").kind, Kind::Node);
        assert!(get("children").required);
        assert_eq!(get("count").kind, Kind::Num);
        assert_eq!(get("onPress").kind, Kind::Func);
        assert_eq!(get("data-id").kind, Kind::Str);
        assert_eq!(c.open, vec!["ButtonHTMLAttributes<HTMLButtonElement>".to_string()]);
    }

    #[test]
    fn forward_ref_and_fc() {
        let src = "type P = { tone: 'a' | 'b'; label?: string };\nexport const Chip = React.forwardRef<HTMLDivElement, P>(({ tone = 'a' }, ref) => null);\nexport const Tag: React.FC<{ on: boolean }> = ({ on }) => null;";
        let c = parse(src, "x.tsx", Some("Chip")).unwrap();
        assert_eq!(c.get("tone").unwrap().default.as_deref(), Some("a"));
        assert_eq!(c.get("label").unwrap().kind, Kind::Str);
        let t = parse(src, "x.tsx", Some("Tag")).unwrap();
        assert_eq!(t.get("on").unwrap().kind, Kind::Bool);
        assert_eq!(components_in(src), vec!["Chip".to_string(), "Tag".to_string()]);
    }

    #[test]
    fn vue_and_svelte() {
        let vue = "<template><button/></template>\n<script setup lang=\"ts\">\nconst props = withDefaults(defineProps<{\n  size?: 'sm' | 'lg'\n  label: string\n}>(), { size: 'sm' });\n</script>";
        let c = parse(vue, "components/AppButton.vue", None).unwrap();
        assert_eq!(c.name, "AppButton");
        assert_eq!(c.get("size").unwrap().default.as_deref(), Some("sm"));
        assert!(c.get("label").unwrap().required);
        let svelte = "<script lang=\"ts\">\n  import type { Snippet } from 'svelte';\n  interface Props { kind?: 'info' | 'warn'; children: Snippet; open?: boolean }\n  let { kind = 'info', children, open = false }: Props = $props();\n</script>\n<div>{@render children()}</div>";
        let s = parse(svelte, "Note.svelte", None).unwrap();
        assert_eq!(s.get("kind").unwrap().kind, Kind::Enum(vec!["info".into(), "warn".into()]));
        assert_eq!(s.get("children").unwrap().kind, Kind::Node);
        assert_eq!(s.get("open").unwrap().default.as_deref(), Some("false"));
        let old = "<script>\n  export let title: string;\n  export let tone: 'a' | 'b' = 'a';\n</script>";
        let o = parse(old, "Old.svelte", None).unwrap();
        assert!(o.get("title").unwrap().required);
        assert_eq!(o.get("tone").unwrap().default.as_deref(), Some("a"));
    }
}
