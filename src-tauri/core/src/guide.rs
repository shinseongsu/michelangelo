//! Reading the guide by section: `get_guide({ section })` returns one heading and what is under it
//! (its sub-sections included) from the format guide or the project's `design/guidelines.md`, and
//! `get_guide({ section: "list" })` lists the headings. A long guide then costs an agent only the
//! part it needs.

use crate::check::GUIDELINES_FILE;

/// One heading of a Markdown text: its level (`##` is 2), title, and the lines it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub source: &'static str,
    pub level: usize,
    pub title: String,
    pub start: usize,
    pub end: usize,
}

/// The headings of a Markdown text, leaving out lines inside code fences.
pub fn sections(text: &str, source: &'static str) -> Vec<Section> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    let mut fence = false;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let level = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&level) && t[level..].starts_with(' ') {
            found.push((i, level, t[level..].trim().trim_end_matches('#').trim().to_string()));
        }
    }
    found
        .iter()
        .enumerate()
        .map(|(k, (start, level, title))| {
            let end = found[k + 1..].iter().find(|(_, l, _)| l <= level).map_or(lines.len(), |(i, _, _)| *i);
            Section { source, level: *level, title: title.clone(), start: *start, end }
        })
        .collect()
}

/// A heading as people type it: lower case, without the Korean name in parentheses or punctuation.
fn plain(s: &str) -> String {
    let no_paren = match s.find(" (") {
        Some(i) if s.ends_with(')') => &s[..i],
        _ => s,
    };
    no_paren.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The list of sections, indented by level, with where each comes from.
pub fn outline(guide: &str, guidelines: Option<&str>) -> String {
    let mut out = vec!["Sections of the guide. Call get_guide with section set to a heading (or the start of one).".to_string()];
    let mut add = |text: &str, source: &'static str| {
        for s in sections(text, source).iter().filter(|s| s.level >= 2) {
            out.push(format!("{}- {} ({} lines)", "  ".repeat(s.level - 2), s.title, s.end - s.start));
        }
    };
    add(guide, "guide");
    if let Some(g) = guidelines.filter(|g| !g.trim().is_empty()) {
        out.push(format!("\nProject guidelines ({GUIDELINES_FILE}):"));
        let mut list = Vec::new();
        for s in sections(g, "guidelines") {
            list.push(format!("{}- {} ({} lines)", "  ".repeat(s.level.saturating_sub(1)), s.title, s.end - s.start));
        }
        out.extend(list);
    }
    out.join("\n")
}

/// The text of the section `wanted`: an exact heading first (with or without its Korean name), then
/// one that starts with it, then one that contains it. Several partial matches are an error that
/// lists them.
pub fn section(guide: &str, guidelines: Option<&str>, wanted: &str) -> Result<String, String> {
    let texts: Vec<(&str, &'static str)> = std::iter::once((guide, "guide")).chain(guidelines.map(|g| (g, "guidelines"))).collect();
    let all: Vec<(Section, &str)> = texts.iter().flat_map(|(t, src)| sections(t, src).into_iter().map(move |s| (s, *t))).collect();
    let want = plain(wanted);
    if want.is_empty() {
        return Err("section이 비어 있습니다. section: \"list\"로 목록을 보세요".into());
    }
    let pick = |test: &dyn Fn(&str) -> bool| -> Vec<&(Section, &str)> {
        all.iter().filter(|(s, _)| test(&plain(&s.title)) || test(&s.title.to_lowercase())).collect()
    };
    let lower = wanted.trim().to_lowercase();
    let mut hits = pick(&|t| t == want || t == lower);
    if hits.is_empty() {
        hits = pick(&|t| t.starts_with(&want));
    }
    if hits.is_empty() {
        hits = pick(&|t| t.contains(&want));
    }
    match hits.as_slice() {
        [] => Err(format!("\"{wanted}\" 절을 찾지 못했습니다. section: \"list\"로 목록을 보세요")),
        [(s, text), ..] if hits.len() == 1 || hits.iter().all(|(h, _)| h.title == s.title && h.source == s.source) => {
            let lines: Vec<&str> = text.lines().collect();
            let body = lines[s.start..s.end].join("\n");
            Ok(if s.source == "guidelines" { format!("From the project guidelines ({GUIDELINES_FILE}):\n\n{body}\n") } else { format!("{body}\n") })
        }
        many => Err(format!(
            "\"{wanted}\"에 맞는 절이 여러 개입니다. 하나를 고르세요:\n{}",
            many.iter().map(|(s, _)| format!("- {}{}", s.title, if s.source == "guidelines" { " (guidelines)" } else { "" })).collect::<Vec<_>>().join("\n")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUIDE: &str = "# Guide\n\nIntro.\n\n## Checks (점검)\n\nThree checks.\n\n```json\n# not a heading\n```\n\n### Rules file\n\nRules.\n\n## Review notes (메모)\n\nNotes.\n";

    #[test]
    fn finds_sections_by_heading() {
        let s = sections(GUIDE, "guide");
        assert_eq!(
            s.iter().map(|x| (x.level, x.title.as_str())).collect::<Vec<_>>(),
            [(1, "Guide"), (2, "Checks (점검)"), (3, "Rules file"), (2, "Review notes (메모)")]
        );
        assert_eq!(
            section(GUIDE, None, "checks").unwrap(),
            "## Checks (점검)\n\nThree checks.\n\n```json\n# not a heading\n```\n\n### Rules file\n\nRules.\n\n"
        );
        assert_eq!(section(GUIDE, None, "메모").unwrap(), "## Review notes (메모)\n\nNotes.\n");
        assert_eq!(section(GUIDE, None, "Rules").unwrap(), "### Rules file\n\nRules.\n\n");
        let g = "# Voice\n\nShort.\n\n# Spacing\n\n8px grid.\n";
        assert_eq!(section(GUIDE, Some(g), "voice").unwrap(), "From the project guidelines (design/guidelines.md):\n\n# Voice\n\nShort.\n\n");
        assert!(section(GUIDE, Some(g), "e").unwrap_err().contains("여러 개"));
        assert!(section(GUIDE, None, "nope").is_err());
        let list = outline(GUIDE, Some(g));
        assert!(list.contains("- Checks (점검) (") && list.contains("  - Rules file (") && list.contains("- Voice ("), "{list}");
    }
}
