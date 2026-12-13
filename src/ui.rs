use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, BorderType, Paragraph};
use ratatui::Frame;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::{Editor, Mode};
use crate::markdown;

pub enum Action {
    Continue,
    Quit,
}

fn blink_on() -> bool {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_millis() / 500) % 2 == 0)
        .unwrap_or(true)
}

fn centered(text: &str, width: usize, style: Style) -> Line<'static> {
    let w = text.chars().count();
    let pad = width.saturating_sub(w) / 2;
    Line::from(vec![
        Span::styled(" ".repeat(pad), Style::new()),
        Span::styled(text.to_string(), style),
    ])
}

pub fn draw(f: &mut Frame, ed: &mut Editor, splash: bool) {
    ed.clear_stale_message();
    if splash {
        draw_splash(f, ed);
        return;
    }
    if ed.show_help {
        draw_panes(f, ed);
        draw_help(f, ed);
        return;
    }
    draw_panes(f, ed);
}

fn draw_panes(f: &mut Frame, ed: &mut Editor) {
    let area = f.area();
    let vertical =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(area);
    let horizontal = Layout::horizontal([
        Constraint::Percentage(50),
        Constraint::Length(1),
        Constraint::Percentage(50),
    ])
    .split(vertical[0]);

    // ---- editor pane ----
    let border_style = ed.theme.dim_style();
    let title = Span::styled(
        format!(
            " {}{} ",
            ed.file_name(),
            if ed.dirty { "*" } else { "" }
        ),
        Style::new().fg(ed.theme.accent()).add_modifier(Modifier::BOLD),
    );
    let block = Block::new()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(title);
    let inner = block.inner(horizontal[0]);
    f.render_widget(block, horizontal[0]);

    let gutter_w = ed.lines.len().max(1).to_string().len();
    let text_h = inner.height as usize;
    let text_w = inner.width as usize;
    ed.pane_h = text_h;
    ed.ensure_visible(text_h, text_w.saturating_sub(gutter_w + 2));

    let dim_style = ed.theme.dim_style();
    let base_style = Style::new().fg(ed.theme.base());
    let mut lines_text: Vec<Line> = Vec::new();
    for i in ed.top..(ed.top + text_h).min(ed.lines.len()) {
        let content: String = ed.lines[i].chars().skip(ed.left).collect();
        lines_text.push(Line::from(vec![
            Span::styled(format!("{:>width$} ", i + 1, width = gutter_w), dim_style),
            Span::styled("\u{2502} ", dim_style),
            Span::styled(content, base_style),
        ]));
    }
    f.render_widget(Paragraph::new(lines_text), inner);

    if !ed.focus_preview {
        let cx = (inner.x as usize + 1 + gutter_w + 2 + ed.col.saturating_sub(ed.left)) as u16;
        let cy = (inner.y as usize + ed.row.saturating_sub(ed.top)) as u16;
        if cx < inner.x + inner.width && cy < inner.y + inner.height {
            f.set_cursor_position((cx, cy));
        }
    }

    // ---- preview pane ----
    let ptitle = Span::styled(
        format!(
            " PREVIEW {} ",
            if ed.focus_preview { "\u{25cf}" } else { "" }
        ),
        Style::new().fg(ed.theme.accent()).add_modifier(Modifier::BOLD),
    );
    let pblock = Block::new()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(ptitle);
    let pinner = pblock.inner(horizontal[2]);
    f.render_widget(pblock, horizontal[2]);

    let text = ed.lines.join("\n");
    let md = markdown::render(&text, pinner.width as usize, ed.theme);
    let ptop = ed.preview_top.min(md.len().saturating_sub(1));
    let vis: Vec<Line> = md.iter().skip(ptop).take(pinner.height as usize).cloned().collect();
    f.render_widget(Paragraph::new(vis), pinner);

    draw_status(f, vertical[1], ed);
}

fn draw_status(f: &mut Frame, area: Rect, ed: &Editor) {
    let accent = ed.theme.accent();
    let blink = blink_on();

    if ed.mode == Mode::Command {
        let bar = Style::new().bg(accent).fg(Color::Black);
        let caret = if blink { "\u{258E}" } else { " " };
        // ed.command already starts with ':' — don't add another one
        let line = Line::from(vec![Span::styled(
            format!("{}{}", ed.command, caret),
            bar.add_modifier(Modifier::BOLD),
        )]);
        f.render_widget(Paragraph::new(line).style(bar), area);
        return;
    }

    let bar = Style::new().bg(accent).fg(Color::Black);
    let mode_tag = if ed.mode == Mode::Insert { "[ INS ]" } else { "[ NOR ]" };
    let mode_style = if ed.mode == Mode::Insert && !blink {
        bar.add_modifier(Modifier::DIM)
    } else {
        bar.add_modifier(Modifier::BOLD)
    };

    let words: usize = ed.lines.iter().map(|l| l.split_whitespace().count()).sum();
    let left = vec![
        Span::styled(format!(" {} ", mode_tag), mode_style),
        Span::styled(
            format!(" {}{} ", ed.file_name(), if ed.dirty { "*" } else { "" }),
            bar,
        ),
        Span::styled(format!(" {}:{} ", ed.row + 1, ed.col + 1), bar),
        Span::styled(format!(" {} words ", words), bar),
        Span::styled(format!(" {} ", ed.theme.name()), bar.add_modifier(Modifier::DIM)),
    ];
    let left_w: usize = left
        .iter()
        .map(|s| s.content.chars().count())
        .sum();

    let mut right = ed.message.clone().unwrap_or_else(|| ":? help".to_string());
    // Keep the message inside the bar so it never gets cut off.
    let avail = area.width.saturating_sub((left_w + 1) as u16) as usize;
    if right.chars().count() > avail {
        right = right.chars().take(avail).collect();
    }
    let right_w = right.chars().count();
    let pad = area.width.saturating_sub((left_w + right_w + 1) as u16) as usize;

    let mut spans = left;
    spans.push(Span::styled(" ".repeat(pad), bar));
    spans.push(Span::styled(right, bar));
    f.render_widget(Paragraph::new(Line::from(spans)).style(bar), area);
}

const HELP_KEYS: [(&str, &str); 20] = [
    ("i / a / o", "insert mode"),
    ("Esc", "normal mode"),
    (":w  :q  :q!  :wq", "save / quit / force / save+quit"),
    (":w <path>", "save as → notes dir"),
    (":o <path>", "open or create a file"),
    (":n [path]", "new empty file"),
    (":theme", "cycle phosphor theme"),
    ("?", "toggle this help"),
    ("hjkl / arrows", "move cursor"),
    ("PgUp / PgDn", "full page cursor move"),
    ("w b e  0 $", "word / line moves"),
    ("gg / G", "top / bottom"),
    ("dd", "delete line"),
    ("yy / p", "yank / paste line"),
    ("x", "delete char forward"),
    ("u / Ctrl-R", "undo / redo"),
    ("Tab", "switch pane focus"),
    ("Ctrl-S", "save"),
    ("Ctrl-D / Ctrl-U", "half page move"),
    ("Ctrl-C", "quit (asks if unsaved)"),
];

fn draw_help(f: &mut Frame, ed: &Editor) {
    let area = f.area();
    let w = 54usize.min(area.width as usize).saturating_sub(2).max(24);
    // box height = entries + trailing blank + prompt + 2 border rows
    let h = (HELP_KEYS.len() + 4).min(area.height as usize).max(6);
    let x = area.x + area.width.saturating_sub(w as u16) / 2;
    let y = area.y + area.height.saturating_sub(h as u16) / 2;
    let popup = Rect {
        x,
        y,
        width: w as u16,
        height: h as u16,
    };
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(ed.theme.accent()))
        .title(Span::styled(
            " HELP ",
            Style::new().fg(ed.theme.accent()).add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let mut lines: Vec<Line> = Vec::new();
    for (k, d) in HELP_KEYS {
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<16}", k),
                Style::new().fg(ed.theme.accent()).add_modifier(Modifier::BOLD),
            ),
            Span::styled(d.to_string(), Style::new().fg(ed.theme.base())),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(centered(
        "press ? or esc to close",
        inner.width as usize,
        ed.theme.dim_style(),
    ));
    // On short terminals drop whole lines instead of clipping mid-line.
    lines.truncate(inner.height as usize);
    f.render_widget(Paragraph::new(lines), inner);
}

fn glyph(c: char) -> Option<&'static [&'static str]> {
    match c {
        'P' => Some(&["####.", "#...#", "####.", "#....", "#...."]),
        'H' => Some(&["#...#", "#...#", "#####", "#...#", "#...#"]),
        'O' => Some(&[".###.", "#...#", "#...#", "#...#", ".###."]),
        'S' => Some(&[".####", "#....", ".###.", "....#", "####."]),
        'R' => Some(&["####.", "#...#", "####.", "#..#.", "#...#"]),
        'A' => Some(&[".###.", "#...#", "#####", "#...#", "#...#"]),
        'D' => Some(&["####.", "#...#", "#...#", "#...#", "####."]),
        _ => None,
    }
}

fn banner_lines(text: &str) -> Vec<String> {
    let glyphs: Vec<&[&str]> = text.chars().filter_map(glyph).collect();
    (0..5)
        .map(|r| {
            glyphs
                .iter()
                .map(|g| g[r])
                .collect::<Vec<_>>()
                .join(" ")
                .replace('#', "\u{2588}")
                .replace('.', " ")
        })
        .collect()
}

fn draw_splash(f: &mut Frame, ed: &Editor) {
    let area = f.area();
    let banner = banner_lines("PHOSPHORPAD");
    let bw = banner.first().map_or(0, |l| l.chars().count());
    let w = (bw + 4).min(area.width as usize).max(20);
    // box height = blank + banner(5) + blank + subtitle + version + blank + prompt + 2 borders
    let h = 13usize.min(area.height as usize).max(6);
    let x = area.x + area.width.saturating_sub(w as u16) / 2;
    let y = area.y + area.height.saturating_sub(h as u16) / 2;
    let popup = Rect {
        x,
        y,
        width: w as u16,
        height: h as u16,
    };
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(ed.theme.accent()));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let accent_style = Style::new().fg(ed.theme.accent()).add_modifier(Modifier::BOLD);
    let mut lines = vec![Line::from("")];
    for b in &banner {
        lines.push(centered(b, inner.width as usize, accent_style));
    }
    lines.push(Line::from(""));
    lines.push(centered(
        "RETRO MARKDOWN EDITOR",
        inner.width as usize,
        Style::new().fg(ed.theme.base()),
    ));
    lines.push(centered(
        &format!("v{}", env!("CARGO_PKG_VERSION")),
        inner.width as usize,
        ed.theme.dim_style(),
    ));
    lines.push(Line::from(""));
    if blink_on() {
        lines.push(centered(
            "\u{25b6} press any key \u{25c0}",
            inner.width as usize,
            accent_style,
        ));
    } else {
        lines.push(Line::from(""));
    }
    // On short terminals drop whole lines instead of clipping mid-line.
    lines.truncate(inner.height as usize);
    f.render_widget(Paragraph::new(lines), inner);
}
