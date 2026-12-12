//! The rules file, `design/check-rules.json`. Rules are set like ESLint: `"off"`, `"info"`, `"warn"`,
//! `"error"`, or `[severity, value]` for rules that take a value. A missing file means the defaults.

use std::collections::HashMap;

use serde_json::Value;

use super::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Off,
    Info,
    Warn,
    Error,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Off => "off",
            Severity::Info => "info",
            Severity::Warn => "warn",
            Severity::Error => "error",
        }
    }

    fn parse(v: &Value) -> Option<Severity> {
        [Severity::Off, Severity::Info, Severity::Warn, Severity::Error].into_iter().find(|s| v.as_str() == Some(s.as_str()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RuleValue {
    None,
    Num(f64),
    Str(&'static str),
}

pub struct RuleInfo {
    pub id: &'static str,
    pub kind: Kind,
    pub severity: Severity,
    pub value: RuleValue,
    /// One line for people, shown in the editor and the guide.
    pub label: &'static str,
}

const fn rule(id: &'static str, kind: Kind, severity: Severity, value: RuleValue, label: &'static str) -> RuleInfo {
    RuleInfo { id, kind, severity, value, label }
}

pub const RULES: [RuleInfo; 18] = [
    rule("token-color", Kind::Design, Severity::Warn, RuleValue::None, "색을 직접 쓰지 않고 색 토큰 쓰기"),
    rule("token-radius", Kind::Design, Severity::Warn, RuleValue::None, "모서리 값에 토큰 쓰기"),
    rule("token-spacing", Kind::Design, Severity::Warn, RuleValue::None, "간격·여백에 토큰 쓰기"),
    rule("token-font-size", Kind::Design, Severity::Warn, RuleValue::None, "글자 크기에 토큰 쓰기"),
    rule("pattern-primary-action", Kind::Design, Severity::Warn, RuleValue::None, "화면 패턴에 맞는 주요 버튼 위치"),
    rule("component-detached", Kind::Design, Severity::Warn, RuleValue::None, "메인 컴포넌트와 같은 모양인데 인스턴스가 아닌 레이어"),
    rule("contrast", Kind::Accessibility, Severity::Error, RuleValue::None, "글자 대비 WCAG AA (4.5:1, 큰 글씨 3:1)"),
    rule("touch-target-min", Kind::Accessibility, Severity::Error, RuleValue::Num(24.0), "누르는 영역 최소 크기 (px)"),
    rule("touch-target", Kind::Accessibility, Severity::Warn, RuleValue::Num(44.0), "누르는 영역 권장 크기 (px)"),
    rule("image-alt", Kind::Accessibility, Severity::Warn, RuleValue::None, "이미지 대체 텍스트(alt)"),
    rule("pressable-name", Kind::Accessibility, Severity::Error, RuleValue::None, "아이콘만 있는 링크·버튼의 이름(ariaLabel)"),
    rule("text-scale-fixed", Kind::Accessibility, Severity::Info, RuleValue::None, "글자 배율 모드에서 커지지 않는 글자"),
    rule("large-text-clip", Kind::Accessibility, Severity::Warn, RuleValue::None, "큰 글씨 모드에서 잘릴 것 같은 글자(추정)"),
    rule("button-states", Kind::Accessibility, Severity::Warn, RuleValue::None, "버튼 컴포넌트의 눌림·비활성 상태"),
    rule("dictionary", Kind::Writing, Severity::Warn, RuleValue::None, "바꿀 말 사전"),
    rule("ending", Kind::Writing, Severity::Off, RuleValue::Str("haeyo"), "문장 끝맺음 (haeyo: 해요체, hamnida: 합니다체)"),
    rule("no-title-period", Kind::Writing, Severity::Warn, RuleValue::None, "제목·버튼 문구 끝에 마침표 쓰지 않기"),
    rule("no-double-space", Kind::Writing, Severity::Warn, RuleValue::None, "띄어쓰기 두 번 쓰지 않기"),
];

/// One entry of the writing dictionary: `find` (one phrase or several) becomes `replace`.
#[derive(Debug, Clone, PartialEq)]
pub struct DictEntry {
    pub find: Vec<String>,
    pub replace: String,
    pub note: Option<String>,
    /// Whether the fix may be applied without review; default true.
    pub auto: bool,
    /// `any`, `title`, `label`, or `body`.
    pub place: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    settings: HashMap<&'static str, (Severity, Option<Value>)>,
    pub dictionary: Vec<DictEntry>,
    /// Text at least this size (px) counts as a title when its name does not say.
    pub title_min_font_size: f64,
    /// Screen pattern name → where its primary action goes (`bottom` or `top`).
    pub patterns: Vec<(String, String)>,
    /// Words in a layer's name, id, or component that mark it as the primary action.
    pub primary_names: Vec<String>,
    /// Problems with the rules file; the defaults are used for those parts.
    pub errors: Vec<String>,
    /// Canvas pages (ids or names) the checks leave out, such as story or reference pages.
    pub skip_pages: Vec<String>,
    /// Page id → name, filled in by `with_pages` so `skips` can match names too.
    pub page_names: HashMap<String, String>,
    /// Whether a rules file was given.
    pub from_file: bool,
}

impl Config {
    pub fn severity(&self, id: &str) -> Severity {
        self.settings.get(id).map_or(Severity::Off, |s| s.0)
    }

    pub fn number(&self, id: &str) -> Option<f64> {
        self.settings.get(id).and_then(|s| s.1.as_ref()).and_then(Value::as_f64)
    }

    /// Whether checks leave this canvas page out.
    pub fn skips(&self, page: &str) -> bool {
        let name = self.page_names.get(page).map(String::as_str);
        self.skip_pages.iter().any(|p| p == page || Some(p.as_str()) == name)
    }

    /// Learns the document's page names, so `skipPages` may name a page instead of giving its id.
    pub fn with_pages(mut self, doc: &Value) -> Config {
        self.page_names = crate::doc::canvas_pages(doc).into_iter().map(|(id, name)| (id, crate::js::string(Some(&name)))).collect();
        self
    }

    pub fn text(&self, id: &str) -> Option<&str> {
        self.settings.get(id).and_then(|s| s.1.as_ref()).and_then(Value::as_str)
    }
}

impl Default for Config {
    fn default() -> Self {
        read_config(None)
    }
}

fn default_value(d: RuleValue) -> Option<Value> {
    match d {
        RuleValue::None => None,
        RuleValue::Num(n) => Some(Value::from(n)),
        RuleValue::Str(s) => Some(Value::from(s)),
    }
}

fn strings(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::String(s) if !s.is_empty() => Some(vec![s.clone()]),
        Value::Array(list) => {
            let out: Vec<String> = list.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect();
            (out.len() == list.len() && !out.is_empty()).then_some(out)
        }
        _ => None,
    }
}

/// Reads `design/check-rules.json` (or the defaults when there is none), listing what it had to ignore.
pub fn read_config(text: Option<&str>) -> Config {
    let mut config = Config {
        settings: RULES.iter().map(|r| (r.id, (r.severity, default_value(r.value)))).collect(),
        dictionary: Vec::new(),
        title_min_font_size: 20.0,
        patterns: Vec::new(),
        primary_names: ["primary", "cta", "주요"].map(String::from).to_vec(),
        errors: Vec::new(),
        skip_pages: Vec::new(),
        page_names: HashMap::new(),
        from_file: text.is_some(),
    };
    let Some(text) = text else { return config };
    let raw: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            config.errors.push(format!("check-rules.json을 읽지 못해 기본 규칙을 씁니다: {e}"));
            return config;
        }
    };
    let errors = &mut config.errors;
    for (id, setting) in raw.get("rules").and_then(Value::as_object).into_iter().flatten() {
        let Some(info) = RULES.iter().find(|r| r.id == id) else {
            errors.push(format!("rules.{id}: 알 수 없는 규칙이라 무시했습니다"));
            continue;
        };
        let parsed = match setting {
            Value::Array(pair) if pair.len() == 2 => Severity::parse(&pair[0]).map(|s| (s, Some(pair[1].clone()))),
            other => Severity::parse(other).map(|s| (s, default_value(info.value))),
        };
        let valid = parsed.as_ref().is_some_and(|(_, v)| match (info.value, v) {
            (RuleValue::None, _) => true,
            (RuleValue::Num(_), Some(v)) => v.as_f64().is_some_and(|n| n > 0.0),
            (RuleValue::Str(_), Some(v)) => v.as_str().is_some_and(|s| ["haeyo", "hamnida"].contains(&s)),
            _ => false,
        });
        match parsed {
            Some(p) if valid => {
                config.settings.insert(info.id, p);
            }
            _ => errors.push(format!("rules.{id}: \"off\", \"info\", \"warn\", \"error\" 또는 [단계, 값]이어야 해서 기본값을 씁니다")),
        }
    }
    let writing = raw.get("writing");
    for (i, entry) in writing.and_then(|w| w.get("dictionary")).and_then(Value::as_array).into_iter().flatten().enumerate() {
        let find = entry.get("find").and_then(strings);
        let replace = entry.get("replace").and_then(Value::as_str);
        let place = entry.get("where").and_then(Value::as_str).unwrap_or("any");
        match (find, replace) {
            (Some(find), Some(replace)) if ["any", "title", "label", "body"].contains(&place) => config.dictionary.push(DictEntry {
                find,
                replace: replace.to_string(),
                note: entry.get("note").and_then(Value::as_str).map(str::to_string),
                auto: entry.get("auto").and_then(Value::as_bool).unwrap_or(true),
                place: place.to_string(),
            }),
            _ => errors
                .push(format!("writing.dictionary[{i}]: find(문자열 또는 배열)와 replace(문자열)가 필요합니다. where는 any, title, label, body 중 하나입니다")),
        }
    }
    if let Some(v) = writing.and_then(|w| w.get("titleMinFontSize")) {
        match v.as_f64().filter(|n| *n > 0.0) {
            Some(n) => config.title_min_font_size = n,
            None => errors.push("writing.titleMinFontSize: 양수여야 합니다".into()),
        }
    }
    for (name, rule) in raw.get("patterns").and_then(Value::as_object).into_iter().flatten() {
        match rule.get("primaryAction").and_then(Value::as_str).filter(|p| ["bottom", "top"].contains(p)) {
            Some(p) => config.patterns.push((name.clone(), p.to_string())),
            None => errors.push(format!("patterns.{name}.primaryAction: \"bottom\" 또는 \"top\"이어야 합니다")),
        }
    }
    if let Some(v) = raw.get("skipPages") {
        match strings(v) {
            Some(list) => config.skip_pages = list,
            None => errors.push("skipPages: 캔버스 페이지 id나 이름의 배열이어야 합니다".into()),
        }
    }
    if let Some(v) = raw.get("primaryActionNames") {
        match strings(v) {
            Some(list) => config.primary_names = list.into_iter().map(|s| s.to_lowercase()).collect(),
            None => errors.push("primaryActionNames: 문자열 배열이어야 합니다".into()),
        }
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rules_and_reports_mistakes() {
        let c = read_config(Some(
            r#"{ "rules": { "ending": ["error", "haeyo"], "touch-target": ["warn", 48], "contrast": "warn", "nope": "off", "image-alt": "loud" },
                 "writing": { "dictionary": [{ "find": ["클릭하세요", "클릭해 주세요"], "replace": "눌러 주세요" }, { "find": 3 }] },
                 "patterns": { "step": { "primaryAction": "bottom" }, "list": { "primaryAction": "left" } } }"#,
        ));
        assert_eq!(c.severity("ending"), Severity::Error);
        assert_eq!(c.text("ending"), Some("haeyo"));
        assert_eq!(c.number("touch-target"), Some(48.0));
        assert_eq!(c.severity("contrast"), Severity::Warn);
        assert_eq!(c.severity("image-alt"), Severity::Warn, "a bad setting keeps the default");
        assert_eq!(c.dictionary.len(), 1);
        assert_eq!(c.patterns, [("step".to_string(), "bottom".to_string())]);
        assert_eq!(c.errors.len(), 4, "{:?}", c.errors);
        let d = Config::default();
        assert_eq!(d.severity("ending"), Severity::Off);
        assert!(read_config(Some("{ nope")).errors[0].starts_with("check-rules.json"));
    }
}
