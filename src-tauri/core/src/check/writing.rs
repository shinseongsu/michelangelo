//! 문체 점검: copy against the project's writing rules — a dictionary of words to replace, sentence
//! endings (해요체 or 합니다체), no period after a title or button label, and no double spaces.
//! Text is checked where it is written: text layers and `text` in instance, breakpoint, and variant
//! overrides.

use serde_json::{json, Map, Value};

use super::fix::FixOp;
use super::walk::{spots, Spot};
use super::{display_name, josa, Config, Finding, Fix, Report, Severity};
use crate::js;

/// Formal endings and their 해요체 forms, longest first. `입니다` depends on the sound before it.
const TO_HAEYO: [(&str, &str); 24] = [
    ("하시겠습니까", "하시겠어요"),
    ("시겠습니까", "시겠어요"),
    ("하였습니다", "했어요"),
    ("되었습니다", "됐어요"),
    ("하십시오", "하세요"),
    ("주십시오", "주세요"),
    ("했습니다", "했어요"),
    ("됐습니다", "됐어요"),
    ("었습니다", "었어요"),
    ("았습니다", "았어요"),
    ("였습니다", "였어요"),
    ("겠습니다", "겠어요"),
    ("있습니다", "있어요"),
    ("없습니다", "없어요"),
    ("드립니다", "드려요"),
    ("겠습니까", "겠어요"),
    ("입니까", "인가요"),
    ("합니까", "하나요"),
    ("십시오", "세요"),
    ("합니다", "해요"),
    ("됩니다", "돼요"),
    ("갑니다", "가요"),
    ("옵니다", "와요"),
    ("줍니다", "줘요"),
];

/// 해요체 endings and their formal forms, longest first.
const TO_HAMNIDA: [(&str, &str); 14] = [
    ("하시겠어요", "하시겠습니까"),
    ("했어요", "했습니다"),
    ("됐어요", "되었습니다"),
    ("었어요", "었습니다"),
    ("았어요", "았습니다"),
    ("였어요", "였습니다"),
    ("겠어요", "겠습니다"),
    ("있어요", "있습니다"),
    ("없어요", "없습니다"),
    ("이에요", "입니다"),
    ("예요", "입니다"),
    ("해요", "합니다"),
    ("돼요", "됩니다"),
    ("세요", "십시오"),
];

fn has_batchim(c: char) -> Option<bool> {
    let code = c as u32;
    (0xac00..=0xd7a3).contains(&code).then(|| !(code - 0xac00).is_multiple_of(28))
}

fn is_hangul(c: char) -> bool {
    ('\u{ac00}'..='\u{d7a3}').contains(&c)
}

/// What kind of copy a text is, from its layer: `title`, `label`, or `body`.
fn place(layer: &Map<String, Value>, own: &Map<String, Value>, text: &str, config: &Config) -> &'static str {
    // Titles and labels are short phrases; several sentences or long copy is body text whatever its name.
    if sentences(text).len() > 1 || text.chars().count() > 40 {
        return "body";
    }
    let words = format!("{} {}", js::string(layer.get("name")), js::string(layer.get("id"))).to_lowercase();
    let has = |list: &[&str]| list.iter().any(|w| words.contains(w));
    if has(&["button", "btn", "label", "tab", "chip", "badge", "cta", "버튼", "라벨", "레이블", "탭", "칩", "배지"]) {
        return "label";
    }
    if has(&["title", "heading", "headline", "제목", "타이틀", "헤드라인"]) {
        return "title";
    }
    let size = |m: &Map<String, Value>| m.get("style").and_then(|s| s.get("fontSize")).and_then(Value::as_f64);
    if size(own).or_else(|| size(layer)).is_some_and(|s| s >= config.title_min_font_size) {
        "title"
    } else {
        "body"
    }
}

/// Sentences of a text, each with its ending stripped of closing punctuation.
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            out.push(std::mem::take(&mut current));
            continue;
        }
        current.push(c);
        if matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|n| n.is_whitespace()) {
            out.push(std::mem::take(&mut current));
        }
    }
    out.push(current);
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// The sentence with its last word ending changed to `style`; `None` when it already fits, and
/// `Some(None)` when it does not fit but has no safe rewrite.
fn rewrite(sentence: &str, style: &str) -> Option<Option<String>> {
    let body = sentence.trim_end_matches(|c: char| !c.is_alphanumeric());
    let tail = &sentence[body.len()..];
    if !body.chars().last().is_some_and(is_hangul) {
        return None;
    }
    if style == "haeyo" {
        // Formal endings: ㅂ니다/습니다, ㅂ니까/습니까, 십시오. A plain "니까" (because) is not one.
        let before_ni = body.strip_suffix("니다").or_else(|| body.strip_suffix("니까")).and_then(|b| b.chars().last());
        let formal = before_ni.is_some_and(|c| (0xac00..=0xd7a3).contains(&(c as u32)) && (c as u32 - 0xac00) % 28 == 17);
        if !(formal || body.ends_with("십시오")) {
            return None;
        }
        if let Some(stem) = body.strip_suffix("입니다") {
            let ending = match stem.chars().last().and_then(has_batchim) {
                Some(true) => "이에요",
                Some(false) => "예요",
                None => return Some(None),
            };
            return Some(Some(format!("{stem}{ending}{tail}")));
        }
        let found = TO_HAEYO.iter().find(|(from, _)| body.ends_with(from));
        Some(found.map(|(from, to)| format!("{}{to}{}", &body[..body.len() - from.len()], tail)))
    } else {
        if !body.ends_with('요') {
            return None;
        }
        let found = TO_HAMNIDA.iter().find(|(from, _)| body.ends_with(from));
        Some(found.map(|(from, to)| format!("{}{to}{tail}", &body[..body.len() - from.len()])))
    }
}

fn check_text(spot: &Spot, text: &str, config: &Config, out: &mut Vec<Finding>) {
    let layer = spot.layer.unwrap_or(spot.obj);
    let kind = place(layer, spot.obj, text, config);
    let name = display_name(layer, &spot.id);
    let at = spot.loc.key("text");
    let mut push = |rule: &'static str, severity: Severity, message: String, fix: Option<(Fix, bool)>, suggestion: Option<String>| {
        let mut f = Finding::new(rule, severity, spot.id.clone(), &spot.page, at.clone(), message);
        f.context = spot.context.clone();
        f.current = Some(json!(text));
        f.suggestion = suggestion;
        if let Some((fix, safe)) = fix {
            f.fix = Some(fix);
            f.safe = safe;
        }
        f.extra.insert("place".into(), json!(kind));
        out.push(f);
    };

    let severity = config.severity("dictionary");
    if severity != Severity::Off {
        for entry in config.dictionary.iter().filter(|e| e.place == "any" || e.place == kind) {
            let Some(find) = entry.find.iter().find(|f| text.contains(f.as_str())) else { continue };
            let note = entry.note.as_deref().map(|n| format!(" {n}")).unwrap_or_default();
            let message = format!("'{name}'에 '{find}' 대신 '{}'{} 써 주세요.{note}", entry.replace, josa(&entry.replace, "을", "를"));
            let fix = Fix { loc: at.clone(), op: FixOp::Replace { find: find.clone(), with: entry.replace.clone(), word: false, all: true } };
            let after = text.replace(find.as_str(), &entry.replace);
            push("dictionary", severity, message, Some((fix, entry.auto)), Some(after));
        }
    }

    let severity = config.severity("ending");
    let style = config.text("ending").unwrap_or("haeyo");
    if severity != Severity::Off && kind != "label" {
        for sentence in sentences(text) {
            let Some(rewritten) = rewrite(&sentence, style) else { continue };
            let want = if style == "haeyo" { "해요체" } else { "합니다체" };
            let message = match &rewritten {
                Some(r) => format!("'{name}'의 문장 '{sentence}'{} {want}로 맞춰 '{r}'{} 써 주세요.", josa(&sentence, "을", "를"), josa(r, "으로", "로")),
                None => format!("'{name}'의 문장 '{sentence}'{} {want}가 아니에요. 끝맺음을 바꿔 주세요.", josa(&sentence, "이", "가")),
            };
            let fix = rewritten.as_ref().map(|r| (Fix::replace(at.clone(), &sentence, r, false, false), true));
            push("ending", severity, message, fix, rewritten);
        }
    }

    let severity = config.severity("no-title-period");
    let trimmed = text.trim_end();
    if severity != Severity::Off && kind != "body" && !trimmed.contains('\n') && trimmed.ends_with('.') && !trimmed.ends_with("..") {
        let what = if kind == "title" { "제목" } else { "버튼·라벨 문구" };
        let message = format!("{what} '{name}' 끝의 마침표를 빼 주세요.");
        let fix = Fix { loc: at.clone(), op: FixOp::StripSuffix(".".into()) };
        push("no-title-period", severity, message, Some((fix, true)), Some(trimmed.trim_end_matches('.').to_string()));
    }

    let severity = config.severity("no-double-space");
    // Only between words: spaces around symbols (→, ·, brackets) are often set on purpose for rhythm.
    let doubled = text.lines().any(|l| {
        let chars: Vec<char> = l.trim().chars().collect();
        chars.windows(4).any(|w| w[0].is_alphabetic() && w[1] == ' ' && w[2] == ' ' && w[3].is_alphabetic())
    });
    if severity != Severity::Off && doubled {
        let message = format!("'{name}'에 띄어쓰기가 두 번 이상 연달아 있어요.");
        let fix = Fix { loc: at.clone(), op: FixOp::CollapseSpaces };
        let after = super::fix::edit_text(text, &fix.op);
        push("no-double-space", severity, message, Some((fix, true)), after);
    }
}

pub fn check(doc: &Value, config: &Config, page: Option<&str>) -> Report {
    let mut findings = Vec::new();
    let mut texts = 0;
    for spot in spots(doc, page).into_iter().filter(|s| !config.skips(&s.page)) {
        let is_text = spot.is_override || spot.obj.get("type").is_some_and(|t| t == "text");
        let Some(text) = spot.obj.get("text").and_then(Value::as_str).filter(|_| is_text) else { continue };
        if text.trim().is_empty() {
            continue;
        }
        texts += 1;
        check_text(&spot, text, config, &mut findings);
    }
    let mut extra = Map::new();
    extra.insert("texts".into(), json!(texts));
    let mut notes = Vec::new();
    if !config.from_file {
        notes.push(format!("{}이 없어 기본 규칙만 썼어요. 바꿀 말 사전과 끝맺음 규칙은 그 파일에 적어요.", super::RULES_FILE));
    }
    notes.push("제목·버튼 구분은 레이어 이름(title, button 등)과 글자 크기로 정해요.".into());
    extra.insert("notes".into(), json!(notes));
    Report { findings, extra }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_endings() {
        let r = |s: &str, style: &str| rewrite(s, style);
        assert_eq!(r("송금이 완료되었습니다.", "haeyo"), Some(Some("송금이 완료됐어요.".into())));
        assert_eq!(r("확인하시겠습니까?", "haeyo"), Some(Some("확인하시겠어요?".into())));
        assert_eq!(r("오늘은 휴일입니다", "haeyo"), Some(Some("오늘은 휴일이에요".into())));
        assert_eq!(r("이건 사과입니다", "haeyo"), Some(Some("이건 사과예요".into())));
        assert_eq!(r("날씨가 좋습니다", "haeyo"), Some(None));
        assert_eq!(r("보냈어요", "haeyo"), None);
        assert_eq!(r("이름 붙인 공이니까.", "haeyo"), None);
        assert_eq!(r("실수 뒤에도 안심시킵니다.", "haeyo"), Some(None));
        assert_eq!(r("Done.", "haeyo"), None);
        assert_eq!(r("다 됐어요!", "hamnida"), Some(Some("다 되었습니다!".into())));
        assert_eq!(sentences("첫 문장입니다. 둘째예요!\n셋째"), ["첫 문장입니다.", "둘째예요!", "셋째"]);
    }
}
