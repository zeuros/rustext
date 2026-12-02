//! Sublime Text's Find in Files (Ctrl+Shift+F): a panel with the pattern, regex and case
//! toggles, and the matches grouped by file. The folder's trigram index is built on a background
//! thread; Enter searches, a click on a match or F4 / Shift+F4 asks the host to show it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use egui::text::LayoutJob;
use egui::{Key, TextFormat};
use rustext_workspace::{FileMatches, LineMatch, SearchQuery, TrigramIndex, search};

/// Chars of a line shown before its match, when the line is long.
const CONTEXT_CHARS: usize = 40;

/// A match the host should show: select it in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundMatch {
    pub path: PathBuf,
    /// 0-based.
    pub line: usize,
    pub start_column: usize,
    pub end_column: usize,
}

#[derive(Default)]
pub struct FindInFiles {
    query: SearchQuery,
    root: PathBuf,
    index: Option<TrigramIndex>,
    building: Option<Receiver<TrigramIndex>>,
    results: Vec<FileMatches>,
    /// The match F4 last went to, over all files in order.
    current: Option<usize>,
    status: String,
    wants_focus: bool,
    /// A pattern was given before the index was built: it is searched for once it is.
    searches_when_indexed: bool,
    /// F4 moved the current match: the list scrolls to it.
    scrolls_to_current: bool,
}

impl FindInFiles {
    /// Indexes the files under `root` on a background thread, replacing the index.
    pub fn index(&mut self, root: &Path, files: Vec<PathBuf>) {
        let (sender, receiver) = channel();
        std::thread::spawn(move || sender.send(TrigramIndex::build(files)));
        self.root = root.to_path_buf();
        self.building = Some(receiver);
    }

    /// Focuses the pattern box, `pattern` in it when given.
    pub fn focus(&mut self, pattern: Option<&str>) {
        if let Some(pattern) = pattern {
            self.query.pattern = pattern.to_string();
            self.searches_when_indexed = true;
        }
        self.wants_focus = true;
    }

    pub fn has_results(&self) -> bool {
        self.results.iter().any(|file| !file.matches.is_empty())
    }

    /// Runs the search over the index, once it is built.
    pub fn search(&mut self) {
        self.receive_index();
        let Some(index) = &self.index else {
            self.status = "Indexing…".into();
            return;
        };
        self.current = None;
        match search(index, &self.query) {
            Ok(results) => {
                let count: usize = results.iter().map(|file| file.matches.len()).sum();
                self.status = format!("{count} matches in {} files", results.len());
                self.results = results;
            }
            Err(error) => {
                self.status = error.to_string();
                self.results.clear();
            }
        }
    }

    /// The next match after the one shown (the previous one when `backwards`), wrapping around.
    pub fn step(&mut self, backwards: bool) -> Option<FoundMatch> {
        let count: usize = self.results.iter().map(|file| file.matches.len()).sum();
        if count == 0 {
            return None;
        }
        let next = match (self.current, backwards) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(current), false) => (current + 1) % count,
            (Some(current), true) => (current + count - 1) % count,
        };
        self.current = Some(next);
        self.scrolls_to_current = true;
        self.found(next)
    }

    /// Draws the panel's content; returns the match clicked.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<FoundMatch> {
        self.receive_index();
        if self.query_row(ui) || (self.searches_when_indexed && self.index.is_some()) {
            self.searches_when_indexed = false;
            self.search();
        }

        let mut clicked = None;
        let scrolls = std::mem::take(&mut self.scrolls_to_current);
        let rows = self.results.iter().flat_map(|file| file.matches.iter().enumerate().map(move |row| (file, row)));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (flat_index, (file, (index_in_file, found))) in rows.enumerate() {
                if index_in_file == 0 {
                    ui.strong(relative_name(&self.root, &file.path));
                }
                let response = ui.selectable_label(self.current == Some(flat_index), match_line(ui, found));
                if self.current == Some(flat_index) && scrolls {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(flat_index);
                }
            }
        });
        let clicked = clicked?;
        self.current = Some(clicked);
        self.found(clicked)
    }

    /// The pattern box and its toggles; returns whether Enter asked for a search.
    fn query_row(&mut self, ui: &mut egui::Ui) -> bool {
        ui.horizontal(|ui| {
            ui.label("Find in files");
            let edit =
                ui.add(egui::TextEdit::singleline(&mut self.query.pattern).hint_text("Pattern").desired_width(320.0));
            if std::mem::take(&mut self.wants_focus) {
                edit.request_focus();
            }
            ui.toggle_value(&mut self.query.is_regex, ".*").on_hover_text("Regular expression");
            ui.toggle_value(&mut self.query.matches_case, "Aa").on_hover_text("Match case");
            let clicked = ui.button("Find").clicked();
            ui.label(&self.status);
            clicked || (edit.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)))
        })
        .inner
    }

    fn receive_index(&mut self) {
        let Some(index) = self.building.as_ref().and_then(|receiver| receiver.try_recv().ok()) else { return };
        if self.results.is_empty() {
            self.status = format!("{} files indexed", index.file_count());
        }
        self.index = Some(index);
        self.building = None;
    }

    /// The match at `flat_index` over all files.
    fn found(&self, flat_index: usize) -> Option<FoundMatch> {
        let (file, found) =
            self.results.iter().flat_map(|file| file.matches.iter().map(move |found| (file, found))).nth(flat_index)?;
        Some(FoundMatch {
            path: file.path.clone(),
            line: found.line,
            start_column: found.start_column,
            end_column: found.end_column,
        })
    }
}

/// `path` under `root`, with `/` separators.
fn relative_name(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.iter().map(|name| name.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// `found`'s line number and text, its match drawn strong, long lines cut before the match.
fn match_line(ui: &egui::Ui, found: &LineMatch) -> LayoutJob {
    let font_id = egui::TextStyle::Monospace.resolve(ui.style());
    let plain = TextFormat { font_id: font_id.clone(), color: ui.visuals().text_color(), ..TextFormat::default() };
    let strong = TextFormat {
        font_id,
        color: ui.visuals().strong_text_color(),
        background: ui.visuals().selection.bg_fill.gamma_multiply(0.6),
        ..TextFormat::default()
    };
    let chars: Vec<char> = found.line_text.chars().collect();
    let shown_start = found.start_column.saturating_sub(CONTEXT_CHARS);
    let end = found.end_column.min(chars.len());
    let start = found.start_column.min(end);
    let piece = |from: usize, to: usize| chars[from..to].iter().collect::<String>();

    let mut job = LayoutJob::default();
    let ellipsis = if shown_start > 0 { "…" } else { "" };
    job.append(&format!("{:>5}: {ellipsis}", found.line + 1), 0.0, plain.clone());
    job.append(piece(shown_start, start).trim_start(), 0.0, plain.clone());
    job.append(&piece(start, end), 0.0, strong);
    job.append(&piece(end, chars.len()), 0.0, plain);
    job
}
