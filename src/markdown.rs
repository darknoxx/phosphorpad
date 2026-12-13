use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::app::Theme;

pub fn render(text: &str, width: usize, theme: Theme) -> Vec<Line<'static>> {
    let width = width.max(4);
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut in_fence = false;

    let base = Style::new().fg(theme.base());
    let accent = theme.accent();
    let dim_style = theme.dim_style();

    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        let indent = line.len().saturating_sub(trimmed.len());

        // fenced code blocks
        if in_fence {
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = false;
                out.push(blank());
                continue;
            }
            out.push(Line::from(vec![Span::styled(
                raw.to_string(),
                Style::new().fg(accent).bg(Color::DarkGray),
            )]));
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = true;
            if !out.is_empty() && !is_blank(out.last().unwrap()) {
                out.push(blank());
            }
            continue;
        }

        if trimmed.is_empty() {
            let prev_blank = out.last().is_none_or(is_blank);
            if !prev_blank {
                out.push(blank());
            }
            continue;
        }

        // horizontal rule
        if is_hr(trimmed) {
            out.push(Line::from(vec![Span::styled(
                "\u{2500}".repeat(width),
                dim_style,
            )]));
            continue;
        }

        // heading — standard markdown hides the # markers; only the
        // styled text is shown in the preview
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count().min(6);
            let rest = trimmed[level..].trim();
            out.push(Line::from(vec![Span::styled(
                rest.to_string(),
                Style::new().fg(accent).add_modifier(Modifier::BOLD),
            )]));
            out.push(blank());
            continue;
        }

        // blockquote
        if trimmed.starts_with('>') {
            let mut rest = trimmed.trim_start_matches('>');
            rest = rest.trim_start();
            out.push(Line::from(vec![
                Span::styled("\u{258C} ", Style::new().fg(accent)),
                Span::styled(rest.to_string(), dim_style.add_modifier(Modifier::ITALIC)),
            ]));
            continue;
        }

        // list items
        if let Some((marker, rest)) = list_marker(trimmed) {
            let mut spans = vec![Span::styled(
                format!("{}{}", " ".repeat(indent), marker),
                Style::new().fg(accent).add_modifier(Modifier::BOLD),
            )];
            spans.push(Span::styled(" ", base));
            spans.extend(inline_spans(&rest, theme));
            out.extend(wrap_spans(spans, width));
            continue;
        }

        // paragraph
        out.extend(wrap_spans(inline_spans(trimmed, theme), width));
    }

    out
}

fn blank() -> Line<'static> {
    Line::from("")
}

fn is_blank(line: &Line) -> bool {
    line.spans.iter().all(|s| s.content.trim().is_empty())
}

fn is_hr(s: &str) -> bool {
    s.len() >= 3 && s.chars().all(|c| matches!(c, '-' | '*' | '_'))
}

fn list_marker(s: &str) -> Option<(String, String)> {
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = s.strip_prefix(bullet) {
            return Some(("\u{2022}".to_string(), rest.to_string()));
        }
    }
    if s == "-" || s == "*" || s == "+" {
        return Some(("\u{2022}".to_string(), String::new()));
    }
    // ordered list: "1. text"
    let mut digits = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            break;
        }
    }
    if !digits.is_empty() {
        if let Some(rest) = s.strip_prefix(&format!("{}. ", digits)) {
            return Some((format!("{}.", digits), rest.to_string()));
        }
        if s == format!("{}.", digits) {
            return Some((format!("{}.", digits), String::new()));
        }
    }
    None
}

fn inline_spans(text: &str, theme: Theme) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = text.chars().collect();
    let accent = theme.accent();
    let mut i = 0;

    macro_rules! flush {
        () => {
            if !buf.is_empty() {
                spans.push(Span::styled(
                    std::mem::take(&mut buf),
                    Style::new().fg(theme.base()),
                ));
            }
        };
    }

    while i < chars.len() {
        let c = chars[i];
        let rest: String = chars[i + 1..].iter().collect();

        // bold **text**
        if c == '*' && !rest.is_empty() && rest.starts_with('*') {
            if let Some(close) = find_delim(&chars, i + 2, "**") {
                let inner: String = chars[i + 2..close].iter().collect();
                flush!();
                spans.push(Span::styled(
                    inner,
                    Style::new().fg(accent).add_modifier(Modifier::BOLD),
                ));
                i = close + 2;
                continue;
            }
        }
        // italic *text* / _text_ — underscores only count at word
        // boundaries, so identifiers like snake_case stay literal
        let opens_emphasis = c == '*'
            || (c == '_'
                && chars.get(i + 1) != Some(&'_')
                && chars
                    .get(i.saturating_sub(1))
                    .is_none_or(|p| !p.is_alphanumeric()));
        if opens_emphasis {
            if let Some(close) = find_char(&chars, i + 1, c) {
                let inner: String = chars[i + 1..close].iter().collect();
                let closes_emphasis = c == '*'
                    || chars
                        .get(close + 1)
                        .is_none_or(|n| !n.is_alphanumeric());
                if !inner.is_empty() && closes_emphasis {
                    flush!();
                    spans.push(Span::styled(
                        inner,
                        Style::new().fg(accent).add_modifier(Modifier::ITALIC),
                    ));
                    i = close + 1;
                    continue;
                }
            }
        }
        // inline code `text`
        if c == '`' {
            if let Some(close) = find_char(&chars, i + 1, '`') {
                let inner: String = chars[i + 1..close].iter().collect();
                flush!();
                spans.push(Span::styled(
                    inner,
                    Style::new().fg(Color::Black).bg(accent),
                ));
                i = close + 1;
                continue;
            }
        }
        // link [text](url)
        if c == '[' {
            if let Some(close) = find_char(&chars, i + 1, ']') {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(paren) = find_char(&chars, close + 2, ')') {
                        let text_inner: String = chars[i + 1..close].iter().collect();
                        let url: String = chars[close + 2..paren].iter().collect();
                        flush!();
                        spans.push(Span::styled(
                            text_inner,
                            Style::new().fg(accent).add_modifier(Modifier::UNDERLINED),
                        ));
                        spans.push(Span::styled(
                            format!(" ({})", url),
                            theme.dim_style(),
                        ));
                        i = paren + 1;
                        continue;
                    }
                }
            }
        }

        buf.push(c);
        i += 1;
    }
    flush!();
    spans
}

fn find_char(chars: &[char], from: usize, target: char) -> Option<usize> {
    (from..chars.len()).find(|&i| chars[i] == target)
}

fn find_delim(chars: &[char], from: usize, delim: &str) -> Option<usize> {
    let d: Vec<char> = delim.chars().collect();
    if from + d.len() > chars.len() {
        return None;
    }
    for i in from..=chars.len().saturating_sub(d.len()) {
        if chars[i..i + d.len()] == d[..] {
            return Some(i);
        }
    }
    None
}

fn wrap_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    // tokenize into (word-or-space-run, style)
    let mut tokens: Vec<(String, Style)> = Vec::new();
    for sp in spans {
        let mut cur = String::new();
        let mut cur_space = sp.content.starts_with(' ');
        for ch in sp.content.chars() {
            let is_space = ch == ' ';
            if is_space != cur_space && !cur.is_empty() {
                tokens.push((std::mem::take(&mut cur), sp.style));
                cur_space = is_space;
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            tokens.push((cur, sp.style));
        }
    }

    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::new();
    let mut cur_w = 0usize;

    for (tok, style) in tokens {
        let len = tok.chars().count();
        let is_space = tok.starts_with(' ');

        if is_space && cur_w == 0 {
            continue; // skip leading whitespace
        }
        if is_space {
            cur.push(Span::styled(tok, style));
            cur_w += len;
            continue;
        }

        if cur_w + len <= width {
            cur.push(Span::styled(tok, style));
            cur_w += len;
        } else {
            lines.push(Line::from(std::mem::take(&mut cur)));
            cur_w = 0;
            // hard-split very long words
            let mut remaining = tok;
            while remaining.chars().count() > width {
                let head: String = remaining.chars().take(width).collect();
                let tail: String = remaining.chars().skip(width).collect();
                lines.push(Line::from(vec![Span::styled(head, style)]));
                remaining = tail;
            }
            if !remaining.is_empty() {
                let n = remaining.chars().count();
                cur.push(Span::styled(remaining, style));
                cur_w = n;
            }
        }
    }
    if !cur.is_empty() {
        lines.push(Line::from(cur));
    }
    if lines.is_empty() {
        lines.push(blank());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_headings_and_bold() {
        let out = render("# Hello\n\nSome **bold** text here.", 40, Theme::Green);
        assert!(out.iter().any(|l| l.spans.iter().any(|s| s.content.contains("Hello"))));
        assert!(out.iter().any(|l| l.spans.iter().any(|s| s.content == "bold")));
    }

    #[test]
    fn heading_markers_are_hidden() {
        let out = render("# Title\n\n## Sub heading\n", 40, Theme::Green);
        for l in &out {
            for s in &l.spans {
                assert!(!s.content.starts_with('#'), "marker leaked: {:?}", s.content);
            }
        }
        assert!(out.iter().any(|l| l.spans.iter().any(|s| s.content == "Title")));
        assert!(out
            .iter()
            .any(|l| l.spans.iter().any(|s| s.content == "Sub heading")));
    }

    #[test]
    fn wraps_long_paragraph() {
        let long = "word ".repeat(50);
        let out = render(&long, 20, Theme::Amber);
        assert!(out.len() > 1);
        for l in &out {
            let w: usize = l.spans.iter().map(|s| s.content.chars().count()).sum();
            assert!(w <= 21);
        }
    }

    #[test]
    fn code_fence_does_not_panic() {
        let md = "```\nlet x = 1;\n```\nafter";
        let out = render(md, 30, Theme::Paper);
        assert!(!out.is_empty());
    }

    #[test]
    fn underscores_inside_words_stay_literal() {
        let out = render("call snake_case_name() now", 40, Theme::Green);
        let italic: Vec<String> = out
            .iter()
            .flat_map(|l| l.spans.iter())
            .filter(|s| s.style.add_modifier.contains(Modifier::ITALIC))
            .map(|s| s.content.to_string())
            .collect();
        assert!(italic.is_empty(), "unexpected italics: {:?}", italic);
        let plain: String = out
            .iter()
            .flat_map(|l| l.spans.iter())
            .map(|s| s.content.to_string())
            .collect();
        assert!(plain.contains("snake_case_name"));
    }

    #[test]
    fn underscore_emphasis_works_at_word_boundaries() {
        let out = render("this is _emphasised_ text", 40, Theme::Green);
        assert!(out.iter().any(|l| {
            l.spans.iter().any(|s| {
                s.content == "emphasised"
                    && s.style.add_modifier.contains(Modifier::ITALIC)
            })
        }));
    }
}
