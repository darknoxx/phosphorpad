use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Green,
    Amber,
    Paper,
}

impl Theme {
    pub fn next(self) -> Self {
        match self {
            Theme::Green => Theme::Amber,
            Theme::Amber => Theme::Paper,
            Theme::Paper => Theme::Green,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Theme::Green => "GREEN PHOSPHOR",
            Theme::Amber => "AMBER PHOSPHOR",
            Theme::Paper => "PAPER WHITE",
        }
    }

    pub fn accent(&self) -> Color {
        match self {
            Theme::Green => Color::LightGreen,
            Theme::Amber => Color::Yellow,
            Theme::Paper => Color::White,
        }
    }

    pub fn base(&self) -> Color {
        match self {
            Theme::Green => Color::Green,
            Theme::Amber => Color::LightYellow,
            Theme::Paper => Color::Gray,
        }
    }

    pub fn dim_style(&self) -> Style {
        Style::new().fg(self.base()).add_modifier(Modifier::DIM)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Command,
}

pub struct Editor {
    pub lines: Vec<String>,
    pub row: usize,
    pub col: usize,
    pub top: usize,
    pub left: usize,
    pub mode: Mode,
    pub pending: Option<char>,
    pub command: String,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub theme: Theme,
    pub focus_preview: bool,
    pub preview_top: usize,
    pub clipboard: Option<String>,
    pub undo: Vec<Vec<String>>,
    pub redo: Vec<Vec<String>>,
    pub message: Option<String>,
    pub message_at: Option<Instant>,
    pub show_help: bool,
    pub pane_h: usize,
}

impl Editor {
    pub fn new() -> Self {
        Editor {
            lines: vec![String::new()],
            row: 0,
            col: 0,
            top: 0,
            left: 0,
            mode: Mode::Normal,
            pending: None,
            command: String::new(),
            path: None,
            dirty: false,
            theme: Theme::Green,
            focus_preview: false,
            preview_top: 0,
            clipboard: None,
            undo: Vec::new(),
            redo: Vec::new(),
            message: None,
            message_at: None,
            show_help: false,
            pane_h: 1,
        }
    }

    pub fn file_name(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string()),
            None => "[no name]".to_string(),
        }
    }

    pub fn set_message(&mut self, msg: impl Into<String>) {
        self.message = Some(msg.into());
        self.message_at = Some(Instant::now());
    }

    pub fn clear_stale_message(&mut self) {
        if let Some(at) = self.message_at {
            if at.elapsed().as_secs_f64() > 3.0 {
                self.message = None;
                self.message_at = None;
            }
        }
    }

    pub fn reset(&mut self, path: Option<PathBuf>) {
        self.lines = vec![String::new()];
        self.row = 0;
        self.col = 0;
        self.top = 0;
        self.left = 0;
        self.preview_top = 0;
        self.path = path;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
    }

    pub fn open(&mut self, path: &Path) -> io::Result<()> {
        let text = fs::read_to_string(path)?;
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        self.lines = lines;
        self.row = 0;
        self.col = 0;
        self.top = 0;
        self.left = 0;
        self.preview_top = 0;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        Ok(())
    }

    pub fn save(&mut self) -> io::Result<()> {
        let path = match &self.path {
            Some(p) => p.clone(),
            None => return Ok(()),
        };
        fs::write(&path, format!("{}\n", self.lines.join("\n")))?;
        self.dirty = false;
        Ok(())
    }

    fn line_chars(&self) -> Vec<char> {
        self.lines[self.row].chars().collect()
    }

    fn line_len(&self) -> usize {
        self.lines[self.row].chars().count()
    }

    pub fn push_undo(&mut self) {
        self.undo.push(self.lines.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some(snapshot) = self.undo.pop() {
            self.redo.push(self.lines.clone());
            self.lines = snapshot;
            self.row = self.row.min(self.lines.len() - 1);
            self.col = self.col.min(self.lines[self.row].chars().count());
            self.dirty = true;
        } else {
            self.set_message("nothing to undo");
        }
    }

    pub fn redo(&mut self) {
        if let Some(snapshot) = self.redo.pop() {
            self.undo.push(self.lines.clone());
            self.lines = snapshot;
            self.row = self.row.min(self.lines.len() - 1);
            self.col = self.col.min(self.lines[self.row].chars().count());
            self.dirty = true;
        } else {
            self.set_message("nothing to redo");
        }
    }

    pub fn ensure_visible(&mut self, height: usize, width: usize) {
        if self.row < self.top {
            self.top = self.row;
        }
        if height > 0 && self.row >= self.top + height {
            self.top = self.row + 1 - height;
        }
        if self.col < self.left {
            self.left = self.col;
        }
        if width > 0 && self.col >= self.left + width {
            self.left = self.col + 1 - width;
        }
    }

    pub fn insert_char(&mut self, c: char) {
        self.push_undo();
        let line = &mut self.lines[self.row];
        let chars: Vec<char> = line.chars().collect();
        let idx = self.col.min(chars.len());
        let mut s = String::new();
        s.extend(chars[..idx].iter());
        s.push(c);
        s.extend(chars[idx..].iter());
        *line = s;
        self.col += 1;
        self.dirty = true;
    }

    pub fn insert_str(&mut self, s: &str) {
        self.push_undo();
        let line = self.lines[self.row].clone();
        let chars: Vec<char> = line.chars().collect();
        let idx = self.col.min(chars.len());
        let mut out = String::new();
        out.extend(chars[..idx].iter());
        out.push_str(s);
        out.extend(chars[idx..].iter());
        self.lines[self.row] = out;
        self.col += s.chars().count();
        self.dirty = true;
    }

    pub fn insert_newline(&mut self) {
        self.push_undo();
        let chars = self.line_chars();
        let idx = self.col.min(chars.len());
        let head: String = chars[..idx].iter().collect();
        let tail: String = chars[idx..].iter().collect();
        self.lines[self.row] = head;
        self.lines.insert(self.row + 1, tail);
        self.row += 1;
        self.col = 0;
        self.dirty = true;
    }

    pub fn backspace(&mut self) {
        self.push_undo();
        if self.col > 0 {
            let chars = self.line_chars();
            let mut s: String = chars[..self.col - 1].iter().collect();
            s.extend(chars[self.col..].iter());
            self.lines[self.row] = s;
            self.col -= 1;
        } else if self.row > 0 {
            let prev_len = self.lines[self.row - 1].chars().count();
            let merged = format!("{}{}", self.lines[self.row - 1], self.lines[self.row]);
            self.lines[self.row - 1] = merged;
            self.lines.remove(self.row);
            self.row -= 1;
            self.col = prev_len;
        }
        self.dirty = true;
    }

    pub fn delete_forward(&mut self) {
        self.push_undo();
        let len = self.line_len();
        if self.col < len {
            let chars = self.line_chars();
            let mut s: String = chars[..self.col].iter().collect();
            s.extend(chars[self.col + 1..].iter());
            self.lines[self.row] = s;
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].push_str(&next);
        }
        self.dirty = true;
    }

    pub fn delete_line(&mut self) {
        self.push_undo();
        self.lines.remove(self.row);
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.row = self.row.min(self.lines.len() - 1);
        self.col = self.col.min(self.lines[self.row].chars().count());
        self.dirty = true;
    }

    pub fn yank_line(&mut self) {
        self.clipboard = Some(self.lines[self.row].clone());
        self.set_message("yanked line");
    }

    pub fn paste_below(&mut self) {
        if let Some(content) = self.clipboard.clone() {
            self.push_undo();
            self.lines.insert(self.row + 1, content);
            self.row += 1;
            self.col = 0;
            self.dirty = true;
        }
    }

    pub fn word_forward(&mut self) {
        let chars = self.line_chars();
        let mut i = self.col;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        self.col = i;
    }

    pub fn word_back(&mut self) {
        if self.col == 0 {
            return;
        }
        let chars = self.line_chars();
        let mut i = self.col;
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        self.col = i;
    }

    pub fn word_end(&mut self) {
        let chars = self.line_chars();
        let mut i = self.col + 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        self.col = i.saturating_sub(1).min(chars.len().saturating_sub(1));
    }

    pub fn move_down(&mut self) {
        if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = self.col.min(self.line_len());
        }
    }

    pub fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            self.col = self.col.min(self.line_len());
        }
    }
}
