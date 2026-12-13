# phosphorpad

A retro CRT-phosphor styled markdown editor for the terminal, written in Rust
with [ratatui](https://github.com/ratatui/ratatui).

Split-pane editing: vim-like editor on the left, live markdown preview on the
right. Pick your phosphor: **green**, **amber**, or **paper white**.

## Build & run

```sh
cargo run --release -- sample.md
```

## Usage

```
phosphorpad [FILE] [OPTIONS]

  -h, --help      print help
      --no-splash skip the splash screen
```

Starting `phosphorpad` without a file auto-creates a timestamped note
(`note-2026-12-13_1405.md`) in `<documents>/ppad/`, where `<documents>` is
resolved via the XDG user-dirs config (`~/.config/user-dirs.dirs`) — so it
works with `Documents`, `Dokumente`, or any other localized name — falling
back to `~/Documents`. `:w` saves straight into it.

`<documents>/ppad/` is ppad's notes home: every **relative** file name in
`:w`, `:o` and `:n` (and in the CLI argument) is resolved against it, so
`:w mydoc.md` always saves to `<documents>/ppad/mydoc.md` no matter which
directory you launched ppad from. A leading `~` is expanded, and absolute
paths are honored as given. When you save an auto-created note under a new
name, the old note file is removed — the new file is the note from then on.

## Keys

| Key | Action |
| --- | --- |
| `i` `a` `o` `O` | enter insert mode |
| `Esc` | back to normal mode |
| `h j k l` / arrows | move |
| `w b e` `0 $` | word / line-end moves |
| `gg` / `G` | top / bottom |
| `dd` | delete line |
| `yy` / `p` | yank / paste line |
| `x` | delete char |
| `u` / `Ctrl-R` | undo / redo |
| `Tab` | toggle pane focus (scroll preview with `j`/`k`) |
| `PgUp` / `PgDn` | full-page cursor move |
| `Ctrl-S` | save |
| `Ctrl-D` / `Ctrl-U` | half-page move (cursor / preview) |
| `Ctrl-C` | safe quit (refuses while unsaved changes exist) |
| `?` | help overlay |

Like vim, the cursor shape changes with the mode: steady block in normal
mode, vertical bar in insert mode (requires a terminal supporting DECSCUSR).

### Ex commands

| Command | Action |
| --- | --- |
| `:w` | save |
| `:w <path>` | save as (write to another file, buffer keeps its content; if the buffer was the auto-created startup note, that note file is removed) |
| `:q` | quit (refuses while unsaved changes exist) |
| `:q!` | force quit, discarding unsaved changes |
| `:wq` | save and quit |
| `:o <path>` | open a file, or start a new one if it doesn't exist |
| `:n [path]` | new empty file (optionally with a name) |
| `:theme` | cycle phosphor theme |
| `:help` | open help |

## Markdown support

Headings, bold, italic, inline code, links, blockquotes, ordered/unordered
lists, fenced code blocks and horizontal rules — all rendered live with
phosphor-colored ANSI styling and word wrapping.
