//! Sublime Text's Goto Anything (Ctrl+P): a box over the editor where typing narrows the open
//! folder's files fuzzily; moving through the list previews the file, Enter opens it, Escape
//! goes back. `name:12` opens the file at line 12; `@name` lists the folder's definitions
//! instead (Ctrl+Shift+R).

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{Key, TextFormat};
use rustext_workspace::{FileTree, GotoQuery, SymbolIndex, rank};

/// Files listed at most.
const MAX_RESULTS: usize = 50;

/// What the finder asks the host to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GotoEvent {
    /// Show this file without keeping a tab for it: the selection moved onto it.
    Preview { path: PathBuf, line: Option<usize> },
    /// Open this file and keep it: Enter or a click.
    Open { path: PathBuf, line: Option<usize> },
    /// Escape: show what was shown before the finder opened.
    Cancel,
}

/// A row the finder can list: a file, or a definition.
struct Entry {
    /// What the typed pattern is matched against.
    label: String,
    /// Shown after the label, dimmed.
    detail: String,
    path: PathBuf,
    line: Option<usize>,
}

#[derive(Default)]
pub struct GotoAnything {
    is_open: bool,
    typed: String,
    selected: usize,
    previewed: Option<(PathBuf, Option<usize>)>,
}

impl GotoAnything {
    /// Opens the finder with `typed` in its box.
    pub fn open(&mut self, typed: &str) {
        *self = Self { is_open: true, typed: typed.to_string(), ..Self::default() };
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Draws the finder over `ui` when it is open, listing the files of `tree`, or the
    /// definitions of `symbols` when the text typed starts with `@`.
    pub fn show(&mut self, ui: &egui::Ui, tree: &FileTree, symbols: &SymbolIndex) -> Option<GotoEvent> {
        if !self.is_open {
            return None;
        }
        let (entries, pattern) = match self.typed.strip_prefix('@') {
            Some(name) => (symbol_entries(tree.root(), symbols), name.trim().to_string()),
            None => {
                let query = GotoQuery::parse(&self.typed);
                (file_entries(tree, query.line), query.pattern)
            }
        };
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        let matches = rank(&labels, &pattern, MAX_RESULTS);

        let keys = FinderKeys::take(ui.ctx());
        if keys.escape {
            self.is_open = false;
            return Some(GotoEvent::Cancel);
        }
        let last = matches.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(keys.moved).min(last);

        let rows: Vec<(&Entry, &[usize])> =
            matches.iter().map(|found| (&entries[found.index], found.char_indices.as_slice())).collect();
        let (typed_changed, clicked) = egui::Area::new(egui::Id::unique("goto-anything"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 40.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| self.contents(ui, &rows, keys.moved != 0)).inner
            })
            .inner;
        if typed_changed {
            self.selected = 0;
        }

        let chosen = clicked.or(keys.enter.then_some(self.selected)).and_then(|row| rows.get(row));
        if let Some((entry, _)) = chosen {
            self.is_open = false;
            return Some(GotoEvent::Open { path: entry.path.clone(), line: entry.line });
        }
        let selected = rows.get(self.selected).map(|(entry, _)| (entry.path.clone(), entry.line));
        if selected.is_some() && selected != self.previewed {
            self.previewed.clone_from(&selected);
            return selected.map(|(path, line)| GotoEvent::Preview { path, line });
        }
        None
    }

    /// The box and the list of `rows` (entries and their labels' matched chars); returns
    /// whether the text typed changed and the row clicked.
    fn contents(&mut self, ui: &mut egui::Ui, rows: &[(&Entry, &[usize])], moved: bool) -> (bool, Option<usize>) {
        ui.set_width(480.0);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.typed)
                .hint_text("Go to file (name:line), or definition (@name)")
                .desired_width(f32::INFINITY),
        );
        edit.request_focus();

        let mut clicked = None;
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (row, (entry, char_indices)) in rows.iter().enumerate() {
                let response = ui.selectable_label(row == self.selected, highlighted(ui, entry, char_indices));
                if row == self.selected && moved {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(row);
                }
            }
        });
        (edit.changed(), clicked)
    }
}

/// The keys the finder handles, taken before the box sees them.
struct FinderKeys {
    /// Rows the selection moves: 1 down, -1 up.
    moved: isize,
    enter: bool,
    escape: bool,
}

impl FinderKeys {
    fn take(ctx: &egui::Context) -> Self {
        ctx.input_mut(|input| {
            let mut pressed = |key| input.consume_key(egui::Modifiers::NONE, key);
            let moved = isize::from(pressed(Key::ArrowDown)) - isize::from(pressed(Key::ArrowUp));
            Self { moved, enter: pressed(Key::Enter), escape: pressed(Key::Escape) }
        })
    }
}

/// `path` under `root`, with `/` separators.
fn relative_name(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.iter().map(|name| name.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// The files of `tree`, opened at `line`.
fn file_entries(tree: &FileTree, line: Option<usize>) -> Vec<Entry> {
    tree.files()
        .map(|path| Entry {
            label: relative_name(tree.root(), path),
            detail: String::new(),
            path: path.to_path_buf(),
            line,
        })
        .collect()
}

/// The definitions of `symbols`, each with its kind and place.
fn symbol_entries(root: &Path, symbols: &SymbolIndex) -> Vec<Entry> {
    symbols
        .definitions()
        .iter()
        .map(|definition| {
            let line = definition.range.start.line;
            let place = relative_name(root, &definition.path);
            Entry {
                label: definition.name.clone(),
                detail: format!("{}  {place}:{}", definition.kind.label(), line + 1),
                path: definition.path.clone(),
                line: Some(line),
            }
        })
        .collect()
}

/// `entry`'s label with the chars at `char_indices` drawn strong, then its detail dimmed.
fn highlighted(ui: &egui::Ui, entry: &Entry, char_indices: &[usize]) -> LayoutJob {
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let plain = TextFormat { font_id: font_id.clone(), color: ui.visuals().text_color(), ..TextFormat::default() };
    let strong = TextFormat {
        font_id,
        color: ui.visuals().strong_text_color(),
        underline: egui::Stroke::new(1.0, ui.visuals().strong_text_color()),
        ..TextFormat::default()
    };
    let mut job = LayoutJob::default();
    for (index, char) in entry.label.chars().enumerate() {
        let format = if char_indices.binary_search(&index).is_ok() { strong.clone() } else { plain.clone() };
        job.append(char.encode_utf8(&mut [0; 4]), 0.0, format);
    }
    let weak = TextFormat { color: ui.visuals().weak_text_color(), ..plain };
    if !entry.detail.is_empty() {
        job.append(&entry.detail, 12.0, weak);
    }
    job
}
