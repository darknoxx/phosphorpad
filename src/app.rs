use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
    /// True while the buffer points at a note auto-created at startup
    /// (<documents>/ppad/note-*.md). Saving under a new name deletes it.
    pub auto_note: bool,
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
            auto_note: false,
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
        self.auto_note = false;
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
        self.auto_note = false;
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

    /// Write the buffer to an arbitrary path and make it the new save target.
    /// Returns true if a previous auto-created note was removed by the rename.
    pub fn save_as(&mut self, path: &Path) -> io::Result<bool> {
        fs::write(path, format!("{}\n", self.lines.join("\n")))?;
        let old = self.path.replace(path.to_path_buf());
        self.dirty = false;
        let mut removed = false;
        if self.auto_note {
            self.auto_note = false;
            if let Some(prev) = old {
                // Compare resolved paths so "same file via different spelling"
                // never deletes the file we just wrote.
                let differs = match (fs::canonicalize(&prev), fs::canonicalize(path)) {
                    (Ok(a), Ok(b)) => a != b,
                    _ => prev != path,
                };
                if differs {
                    removed = fs::remove_file(&prev).is_ok();
                }
            }
        }
        Ok(removed)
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
        // Already at (or past) the last character — nowhere to move.
        if self.col + 1 >= self.line_len() {
            return;
        }
        let chars = self.line_chars();
        let mut i = self.col + 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        self.col = i - 1; // i > self.col >= 0 and i <= chars.len()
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

// ---------------------------------------------------------------------------
// XDG-aware user directories (language agnostic: works with "Documents",
// "Dokumente", or whatever the system's user-dirs.dirs defines)
// ---------------------------------------------------------------------------

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn expand_home(value: &str, home: &Path) -> PathBuf {
    let home_str = home.to_string_lossy().to_string();
    let home_trimmed = home_str.trim_end_matches('/').to_string();
    let value = value.trim();
    if value == "$HOME" || value == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = value.strip_prefix("$HOME/") {
        return PathBuf::from(format!("{}/{}", home_trimmed, rest));
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return PathBuf::from(format!("{}/{}", home_trimmed, rest));
    }
    PathBuf::from(value)
}

/// Parse the xdg user-dirs file content for XDG_DOCUMENTS_DIR.
pub fn parse_xdg_documents(config: &str, home: &Path) -> Option<PathBuf> {
    for line in config.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("XDG_DOCUMENTS_DIR=") {
            let p = expand_home(rest.trim().trim_matches('"'), home);
            if !p.as_os_str().is_empty() {
                return Some(p);
            }
        }
    }
    None
}

/// The user's documents directory, honoring XDG user-dirs (e.g. "Dokumente"
/// on a German system). Falls back to $HOME/Documents.
pub fn documents_dir() -> Option<PathBuf> {
    let home = home_dir()?;
    let config_path = home.join(".config/user-dirs.dirs");
    if let Ok(content) = fs::read_to_string(&config_path) {
        if let Some(p) = parse_xdg_documents(&content, &home) {
            return Some(p);
        }
    }
    Some(home.join("Documents"))
}

/// Expand a leading `~` or `$HOME` in a user-supplied path.
pub fn expand_user_path(name: &str) -> PathBuf {
    match home_dir() {
        Some(home) => expand_home(name, &home),
        None => PathBuf::from(name),
    }
}

/// Resolve a user-supplied file name for opening/saving:
/// - `~` / `$HOME` prefixes are expanded
/// - absolute paths are used exactly as given
/// - relative names are placed in `<documents>/ppad` — ppad's notes home
pub fn resolve_note_path(name: &str) -> PathBuf {
    let expanded = expand_user_path(name);
    if expanded.is_absolute() {
        return expanded;
    }
    match documents_dir() {
        Some(docs) => docs.join("ppad").join(expanded),
        None => expanded,
    }
}

/// Days since the unix epoch -> (year, month, day) in the proleptic Gregorian
/// calendar (Howard Hinnant's civil_from_days algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Path for a new timestamped note in <documents>/ppad/, e.g.
/// note-2026-12-13_1405.md. Avoids collisions by appending -2, -3, ...
pub fn note_path() -> Option<PathBuf> {
    let dir = documents_dir().and_then(|d| {
        let ppad = d.join("ppad");
        fs::create_dir_all(&ppad).ok()?;
        Some(ppad)
    })?;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let sod = secs.rem_euclid(86_400);
    let base = format!(
        "note-{:04}-{:02}-{:02}_{:02}{:02}",
        y,
        m,
        d,
        sod / 3600,
        (sod % 3600) / 60
    );
    for i in 0..1000 {
        let name = if i == 0 {
            format!("{}.md", base)
        } else {
            format!("{}-{}.md", base, i + 1)
        };
        let p = dir.join(name);
        if !p.exists() {
            return Some(p);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_german_xdg_documents() {
        let home = Path::new("/home/hans");
        let cfg = "XDG_DESKTOP_DIR=\"$HOME/\"\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n";
        assert_eq!(
            parse_xdg_documents(cfg, home),
            Some(PathBuf::from("/home/hans/Dokumente"))
        );
    }

    #[test]
    fn parses_english_xdg_documents() {
        let home = Path::new("/home/noxxboxx");
        let cfg = "XDG_DOCUMENTS_DIR=\"$HOME/Documents\"\n";
        assert_eq!(
            parse_xdg_documents(cfg, home),
            Some(PathBuf::from("/home/noxxboxx/Documents"))
        );
    }

    #[test]
    fn missing_xdg_entry_falls_through() {
        let home = Path::new("/home/hans");
        assert_eq!(parse_xdg_documents("XDG_MUSIC_DIR=\"$HOME/Music\"\n", home), None);
    }

    #[test]
    fn civil_from_days_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(10_957), (2000, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29)); // leap day
    }

    #[test]
    fn save_as_removes_auto_note() {
        let dir = std::env::temp_dir().join(format!("ppad-test-a-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("note-old.md");
        let new = dir.join("renamed.md");
        fs::write(&old, "").unwrap();
        let mut ed = Editor::new();
        ed.auto_note = true;
        ed.path = Some(old.clone());
        ed.lines = vec!["hello".to_string()];
        let removed = ed.save_as(&new).unwrap();
        assert!(removed);
        assert!(new.exists());
        assert!(!old.exists());
        assert_eq!(ed.path, Some(new));
        assert!(!ed.auto_note);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_as_same_path_keeps_file() {
        let dir = std::env::temp_dir().join(format!("ppad-test-b-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("note.md");
        fs::write(&p, "").unwrap();
        let mut ed = Editor::new();
        ed.auto_note = true;
        ed.path = Some(p.clone());
        let removed = ed.save_as(&p).unwrap();
        assert!(!removed);
        assert!(p.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_as_keeps_file_when_not_auto_note() {
        let dir = std::env::temp_dir().join(format!("ppad-test-c-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("user.md");
        let new = dir.join("copy.md");
        fs::write(&old, "content").unwrap();
        let mut ed = Editor::new();
        ed.path = Some(old.clone());
        let removed = ed.save_as(&new).unwrap();
        assert!(!removed);
        assert!(old.exists());
        assert!(new.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resolve_relative_name_goes_to_notes_dir() {
        let docs = documents_dir().unwrap();
        let p = resolve_note_path("abc.md");
        assert_eq!(p, docs.join("ppad").join("abc.md"));
        assert!(p.is_absolute());
    }

    #[test]
    fn resolve_absolute_path_stays() {
        assert_eq!(resolve_note_path("/tmp/x.md"), PathBuf::from("/tmp/x.md"));
    }

    #[test]
    fn resolve_tilde_is_expanded() {
        let home = home_dir().unwrap();
        assert_eq!(resolve_note_path("~/x.md"), home.join("x.md"));
    }

    #[test]
    fn word_end_moves_to_word_end_and_stops_at_eol() {
        let mut ed = Editor::new();
        ed.lines = vec!["ab cd".to_string()];
        ed.col = 0;
        ed.word_end();
        assert_eq!(ed.col, 1); // end of "ab"
        ed.col = 2; // on the space
        ed.word_end();
        assert_eq!(ed.col, 4); // end of "cd"
        ed.col = 5; // already at the line end
        ed.word_end();
        assert_eq!(ed.col, 5); // stays put
    }
}
