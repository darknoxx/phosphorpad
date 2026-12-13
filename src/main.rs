mod app;
mod markdown;
mod ui;

use std::fs;
use std::io;
use std::time::Duration;

use app::{expand_user_path, note_path, resolve_note_path, Editor, Mode};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{cursor, execute, Command};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use ui::{draw, Action};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Default, // blinking block
    Block,   // steady block (normal mode)
    Bar,     // steady vertical bar (insert mode)
}

struct SetCursorShape(CursorShape);

impl Command for SetCursorShape {
    fn write_ansi(&self, f: &mut impl std::fmt::Write) -> std::fmt::Result {
        let code = match self.0 {
            CursorShape::Default => 0,
            CursorShape::Block => 2,
            CursorShape::Bar => 6,
        };
        write!(f, "\x1b[{} q", code)
    }
}

fn apply_cursor_shape(shape: CursorShape) -> io::Result<()> {
    execute!(io::stdout(), SetCursorShape(shape))
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return Ok(());
    }

    let mut ed = Editor::new();
    let mut splash = !args.iter().any(|a| a == "--no-splash");
    if let Some(p) = args.iter().find(|a| !a.starts_with('-')) {
        let direct = expand_user_path(p);
        if direct.exists() {
            if let Err(e) = ed.open(&direct) {
                eprintln!("phosphorpad: could not open {}: {}", p, e);
            }
        } else if direct.is_absolute() {
            eprintln!("phosphorpad: could not open {}: not found", p);
        } else {
            // relative name: fall back to ppad's notes home (<documents>/ppad)
            let note = resolve_note_path(p);
            if note.exists() {
                match ed.open(&note) {
                    Ok(()) => ed.set_message(format!("opened {}", note.display())),
                    Err(e) => ed.set_message(format!("open failed: {}", e)),
                }
            } else {
                ed.reset(Some(note.clone()));
                ed.set_message(format!("new file {} \u{2014} :w to save", note.display()));
            }
        }
    } else {
        // no file given: auto-create a timestamped note in <documents>/ppad/
        match note_path() {
            Some(path) => match fs::write(&path, "").and_then(|_| ed.open(&path)) {
                Ok(()) => {
                    ed.auto_note = true;
                    ed.set_message(format!("new note: {}", path.display()));
                }
                Err(e) => ed.set_message(format!("could not create note: {}", e)),
            },
            None => ed.set_message("no documents dir found — unsaved buffer"),
        }
    }

    enable_raw_mode()?;
    // Restore the terminal if the app panics, so the shell stays usable.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, cursor::Show);
        default_hook(info);
    }));

    let mut stdout = io::stdout();
    // Cursor visibility is managed per frame by ratatui: it shows the real
    // cursor on frames where we set a position (the editor pane) and hides
    // it on frames without one (the splash). Don't touch it manually here.
    execute!(stdout, EnterAlternateScreen)?;
    apply_cursor_shape(CursorShape::Block)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let mut quit = false;
    let mut last_mode = ed.mode;
    while !quit {
        terminal.draw(|f| draw(f, &mut ed, splash))?;
        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) => {
                if splash {
                    if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
                        quit = true;
                    } else {
                        splash = false;
                    }
                    continue;
                }
                quit = matches!(handle_key(&mut ed, key), Action::Quit);
                if ed.mode != last_mode {
                    last_mode = ed.mode;
                    let shape = match ed.mode {
                        Mode::Insert => CursorShape::Bar,
                        _ => CursorShape::Block,
                    };
                    let _ = apply_cursor_shape(shape);
                }
            }
            Event::Resize(_, _) => {}
            _ => {}
        }
    }

    disable_raw_mode()?;
    let _ = apply_cursor_shape(CursorShape::Default);
    execute!(io::stdout(), LeaveAlternateScreen, cursor::Show)?;
    Ok(())
}

fn print_usage() {
    println!("phosphorpad \u{2014} retro CRT phosphor markdown editor\n");
    println!("USAGE: phosphorpad [FILE] [OPTIONS]\n");
    println!("OPTIONS:");
    println!("  -h, --help   print this help");
    println!("      --no-splash   skip the splash screen");
    println!("\nWithout FILE, a new timestamped note is created in");
    println!("<documents>/ppad/ (XDG user-dirs aware). Relative file names");
    println!("in FILE, :w, :o and :n resolve to <documents>/ppad/.\n");
    println!("Inside the editor, press ? for keybindings.");
}

fn do_save(ed: &mut Editor) {
    if ed.path.is_none() {
        ed.set_message("no filename \u{2014} use :o <file>");
        return;
    }
    match ed.save() {
        Ok(()) => ed.set_message(format!("saved {}", ed.file_name())),
        Err(e) => ed.set_message(format!("save failed: {}", e)),
    }
}

/// Quit safely: refuse to exit while the buffer has unsaved changes.
/// Discarding is only possible via the explicit `:q!`.
fn try_quit(ed: &mut Editor) -> Action {
    if ed.dirty {
        ed.set_message("unsaved changes \u{2014} :w to save, :q! to discard");
        Action::Continue
    } else {
        Action::Quit
    }
}

fn handle_key(ed: &mut Editor, key: KeyEvent) -> Action {
    if ed.show_help {
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            return try_quit(ed);
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') => ed.show_help = false,
            _ => {}
        }
        return Action::Continue;
    }
    match ed.mode {
        Mode::Command => handle_command_key(ed, key),
        Mode::Normal => handle_normal_key(ed, key),
        Mode::Insert => handle_insert_key(ed, key),
    }
}

fn handle_command_key(ed: &mut Editor, key: KeyEvent) -> Action {
    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => {
            ed.mode = Mode::Normal;
            ed.command.clear();
        }
        (KeyCode::Enter, _) => return run_command(ed),
        (KeyCode::Backspace, _) => {
            ed.command.pop();
        }
        (KeyCode::Char('c'), KeyModifiers::CONTROL) => return try_quit(ed),
        (KeyCode::Char(c), KeyModifiers::NONE | KeyModifiers::SHIFT) => ed.command.push(c),
        _ => {}
    }
    Action::Continue
}

fn run_command(ed: &mut Editor) -> Action {
    let cmd = ed.command.trim_start_matches(':').trim().to_string();
    ed.command.clear();
    ed.mode = Mode::Normal;
    let mut parts = cmd.splitn(2, char::is_whitespace);
    let name = parts.next().unwrap_or("").to_string();
    let arg = parts.next().unwrap_or("").trim().to_string();

    match name.as_str() {
        "w" | "write" => {
            if arg.is_empty() {
                do_save(ed);
            } else {
                let p = resolve_note_path(&arg);
                if let Some(parent) = p.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                match ed.save_as(&p) {
                    Ok(true) => ed.set_message(format!(
                        "saved as {} — old note removed",
                        p.display()
                    )),
                    Ok(false) => ed.set_message(format!("saved as {}", p.display())),
                    Err(e) => ed.set_message(format!("save failed: {}", e)),
                }
            }
        }
        "q" | "quit" => return try_quit(ed),
        "q!" | "quit!" => return Action::Quit,
        "wq" | "x" => {
            if ed.path.is_none() {
                ed.set_message("no filename \u{2014} use :o <file>");
            } else {
                match ed.save() {
                    Ok(()) => return Action::Quit,
                    Err(e) => ed.set_message(format!("save failed: {}", e)),
                }
            }
        }
        "o" | "e" | "open" => {
            if arg.is_empty() {
                ed.set_message("usage: :o <path>");
            } else {
                let p = resolve_note_path(&arg);
                if p.exists() {
                    match ed.open(&p) {
                        Ok(()) => ed.set_message(format!("opened {}", p.display())),
                        Err(e) => ed.set_message(format!("open failed: {}", e)),
                    }
                } else {
                    ed.reset(Some(p.clone()));
                    ed.set_message(format!("new file {} \u{2014} :w to save", p.display()));
                }
            }
        }
        "n" | "new" => {
            if arg.is_empty() {
                ed.reset(None);
                ed.set_message("new buffer \u{2014} use :w <name> or :o <path> to save");
            } else {
                let p = resolve_note_path(&arg);
                ed.reset(Some(p.clone()));
                ed.set_message(format!("new file {} \u{2014} :w to save", p.display()));
            }
        }
        "theme" | "t" => {
            ed.theme = ed.theme.next();
            ed.set_message(ed.theme.name());
        }
        "help" | "h" => ed.show_help = true,
        "" => {}
        _ => ed.set_message(format!("unknown command :{}", cmd)),
    }
    Action::Continue
}

fn handle_normal_key(ed: &mut Editor, key: KeyEvent) -> Action {
    if ed.focus_preview {
        match (key.code, key.modifiers) {
            (KeyCode::Tab, _) => ed.focus_preview = false,
            (KeyCode::Char('j'), KeyModifiers::NONE) | (KeyCode::Down, _) => {
                ed.preview_top += 1;
            }
            (KeyCode::Char('k'), KeyModifiers::NONE) | (KeyCode::Up, _) => {
                ed.preview_top = ed.preview_top.saturating_sub(1);
            }
            (KeyCode::Char('d'), KeyModifiers::CONTROL) => {
                ed.preview_top += ed.pane_h.max(1);
            }
            (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
                ed.preview_top = ed.preview_top.saturating_sub(ed.pane_h.max(1));
            }
            (KeyCode::Char(':'), KeyModifiers::NONE) => {
                ed.mode = Mode::Command;
                ed.command = ":".to_string();
            }
            (KeyCode::Char('?'), KeyModifiers::NONE) => ed.show_help = true,
            (KeyCode::Char('c'), KeyModifiers::CONTROL) => return try_quit(ed),
            _ => {}
        }
        return Action::Continue;
    }

    if let Some(p) = ed.pending {
        ed.pending = None;
        match (p, key.code) {
            ('d', KeyCode::Char('d')) => {
                ed.delete_line();
                return Action::Continue;
            }
            ('y', KeyCode::Char('y')) => {
                ed.yank_line();
                return Action::Continue;
            }
            ('g', KeyCode::Char('g')) => {
                ed.row = 0;
                ed.col = 0;
                return Action::Continue;
            }
            _ => {}
        }
    }

    match (key.code, key.modifiers) {
        (KeyCode::Char('c'), KeyModifiers::CONTROL) => return try_quit(ed),
        (KeyCode::Char('s'), KeyModifiers::CONTROL) => do_save(ed),
        (KeyCode::Char('r'), KeyModifiers::CONTROL) => ed.redo(),
        (KeyCode::Char('d'), KeyModifiers::CONTROL) => {
            for _ in 0..(ed.pane_h.max(1) / 2) {
                ed.move_down();
            }
        }
        (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
            for _ in 0..(ed.pane_h.max(1) / 2) {
                ed.move_up();
            }
        }
        (KeyCode::PageDown, _) => {
            for _ in 0..ed.pane_h.max(1) {
                ed.move_down();
            }
        }
        (KeyCode::PageUp, _) => {
            for _ in 0..ed.pane_h.max(1) {
                ed.move_up();
            }
        }
        (KeyCode::Char('i'), KeyModifiers::NONE) => ed.mode = Mode::Insert,
        (KeyCode::Char('a'), KeyModifiers::NONE) => {
            let len = ed.lines[ed.row].chars().count();
            ed.col = (ed.col + 1).min(len);
            ed.mode = Mode::Insert;
        }
        (KeyCode::Char('A'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
            ed.col = ed.lines[ed.row].chars().count();
            ed.mode = Mode::Insert;
        }
        (KeyCode::Char('o'), KeyModifiers::NONE) => {
            ed.push_undo();
            ed.lines.insert(ed.row + 1, String::new());
            ed.row += 1;
            ed.dirty = true;
            ed.mode = Mode::Insert;
        }
        (KeyCode::Char('O'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
            ed.push_undo();
            ed.lines.insert(ed.row, String::new());
            ed.dirty = true;
            ed.mode = Mode::Insert;
        }
        (KeyCode::Char('x'), KeyModifiers::NONE) => ed.delete_forward(),
        (KeyCode::Char('p'), KeyModifiers::NONE) => ed.paste_below(),
        (KeyCode::Char('u'), KeyModifiers::NONE) => ed.undo(),
        (KeyCode::Char('h'), KeyModifiers::NONE) | (KeyCode::Left, _) => {
            ed.col = ed.col.saturating_sub(1);
        }
        (KeyCode::Char('l'), KeyModifiers::NONE) | (KeyCode::Right, _) => {
            let len = ed.lines[ed.row].chars().count();
            ed.col = (ed.col + 1).min(len);
        }
        (KeyCode::Char('k'), KeyModifiers::NONE) | (KeyCode::Up, _) => ed.move_up(),
        (KeyCode::Char('j'), KeyModifiers::NONE) | (KeyCode::Down, _) => ed.move_down(),
        (KeyCode::Char('w'), KeyModifiers::NONE) => ed.word_forward(),
        (KeyCode::Char('b'), KeyModifiers::NONE) => ed.word_back(),
        (KeyCode::Char('e'), KeyModifiers::NONE) => ed.word_end(),
        (KeyCode::Char('0'), KeyModifiers::NONE) => ed.col = 0,
        (KeyCode::Char('$'), KeyModifiers::NONE) => {
            ed.col = ed.lines[ed.row].chars().count();
        }
        (KeyCode::Char('G'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
            ed.row = ed.lines.len() - 1;
            ed.col = 0;
        }
        (KeyCode::Tab, _) => ed.focus_preview = true,
        (KeyCode::Char(':'), KeyModifiers::NONE) => {
            ed.mode = Mode::Command;
            ed.command = ":".to_string();
        }
        (KeyCode::Char('?'), KeyModifiers::NONE) => ed.show_help = true,
        (KeyCode::Char(c), KeyModifiers::NONE) if matches!(c, 'd' | 'y' | 'g') => {
            ed.pending = Some(c);
        }
        _ => {}
    }
    Action::Continue
}

fn handle_insert_key(ed: &mut Editor, key: KeyEvent) -> Action {
    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => ed.mode = Mode::Normal,
        (KeyCode::Enter, _) => ed.insert_newline(),
        (KeyCode::Backspace, _) => ed.backspace(),
        (KeyCode::Delete, _) => ed.delete_forward(),
        (KeyCode::Tab, _) => ed.insert_str("    "),
        (KeyCode::Char('c'), KeyModifiers::CONTROL) => return try_quit(ed),
        (KeyCode::Char('s'), KeyModifiers::CONTROL) => do_save(ed),
        (KeyCode::Char(c), KeyModifiers::NONE | KeyModifiers::SHIFT) => ed.insert_char(c),
        (KeyCode::Up, _) => ed.move_up(),
        (KeyCode::Down, _) => ed.move_down(),
        (KeyCode::Left, _) => ed.col = ed.col.saturating_sub(1),
        (KeyCode::Right, _) => {
            let len = ed.lines[ed.row].chars().count();
            ed.col = (ed.col + 1).min(len);
        }
        (KeyCode::Home, _) => ed.col = 0,
        (KeyCode::End, _) => ed.col = ed.lines[ed.row].chars().count(),
        _ => {}
    }
    Action::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirty_editor() -> Editor {
        let mut ed = Editor::new();
        ed.insert_str("unsaved text");
        ed
    }

    #[test]
    fn quit_succeeds_when_clean() {
        let mut ed = Editor::new();
        ed.command = ":q".to_string();
        assert!(matches!(run_command(&mut ed), Action::Quit));
    }

    #[test]
    fn quit_warns_when_dirty() {
        let mut ed = dirty_editor();
        ed.command = ":q".to_string();
        assert!(matches!(run_command(&mut ed), Action::Continue));
        assert!(ed.message.as_deref().unwrap().contains("unsaved"));
    }

    #[test]
    fn bang_quit_discards_and_exits() {
        let mut ed = dirty_editor();
        ed.command = ":q!".to_string();
        assert!(matches!(run_command(&mut ed), Action::Quit));
    }
}
