//! Sublime Text's Goto Anything (Ctrl+P): a box over the editor where typing narrows the open
//! folder's files fuzzily; moving through the list previews the file, Enter opens it, Escape
//! goes back. `name:12` opens the file at line 12.

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{Key, TextFormat};
use rustext_workspace::{FileTree, GotoQuery, rank};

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

    /// Draws the finder over `ui` when it is open, listing the files of `tree`.
    pub fn show(&mut self, ui: &egui::Ui, tree: &FileTree) -> Option<GotoEvent> {
        if !self.is_open {
            return None;
        }
        let relative: Vec<String> = tree.files().map(|path| relative_name(tree.root(), path)).collect();
        let query = GotoQuery::parse(&self.typed);
        let matches = rank(&relative, &query.pattern, MAX_RESULTS);

        let keys = FinderKeys::take(ui.ctx());
        if keys.escape {
            self.is_open = false;
            return Some(GotoEvent::Cancel);
        }
        let last = matches.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(keys.moved).min(last);

        let rows: Vec<(&str, &[usize])> =
            matches.iter().map(|found| (relative[found.index].as_str(), found.char_indices.as_slice())).collect();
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

        let chosen = clicked.or(keys.enter.then_some(self.selected)).and_then(|row| matches.get(row));
        if let Some(found) = chosen {
            self.is_open = false;
            return Some(GotoEvent::Open { path: tree.root().join(&relative[found.index]), line: query.line });
        }
        let selected = matches.get(self.selected).map(|found| (tree.root().join(&relative[found.index]), query.line));
        if selected.is_some() && selected != self.previewed {
            self.previewed.clone_from(&selected);
            return selected.map(|(path, line)| GotoEvent::Preview { path, line });
        }
        None
    }

    /// The box and the list of `rows` (names and their matched chars); returns whether the
    /// text typed changed and the row clicked.
    fn contents(&mut self, ui: &mut egui::Ui, rows: &[(&str, &[usize])], moved: bool) -> (bool, Option<usize>) {
        ui.set_width(480.0);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.typed)
                .hint_text("Go to file (name:line)")
                .desired_width(f32::INFINITY),
        );
        edit.request_focus();

        let mut clicked = None;
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (row, (name, char_indices)) in rows.iter().enumerate() {
                let response = ui.selectable_label(row == self.selected, highlighted(ui, name, char_indices));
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

/// `name` with the chars at `char_indices` drawn strong.
fn highlighted(ui: &egui::Ui, name: &str, char_indices: &[usize]) -> LayoutJob {
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let plain = TextFormat { font_id: font_id.clone(), color: ui.visuals().text_color(), ..TextFormat::default() };
    let strong = TextFormat {
        font_id,
        color: ui.visuals().strong_text_color(),
        underline: egui::Stroke::new(1.0, ui.visuals().strong_text_color()),
        ..TextFormat::default()
    };
    let mut job = LayoutJob::default();
    for (index, char) in name.chars().enumerate() {
        let format = if char_indices.binary_search(&index).is_ok() { strong.clone() } else { plain.clone() };
        job.append(char.encode_utf8(&mut [0; 4]), 0.0, format);
    }
    job
}
