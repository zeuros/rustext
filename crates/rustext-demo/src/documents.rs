//! The editor page's open documents: a tab per file, opened from and saved to disk, Sublime's
//! shortcuts (Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+W) and files dropped on the window,
//! and the opened folder in a sidebar (Ctrl+B), read again on save and when the window is focused;
//! Ctrl+P finds a file of the folder, previewing each file the selection moves onto;
//! Ctrl+Shift+F finds text in the folder's files, F4 / Shift+F4 go through the matches;
//! the folder's definitions are indexed in the background for F12 (when no language server
//! runs) and Ctrl+Shift+R; Ctrl+Shift+B builds, F4 / Shift+F4 go through the problems.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use rustext_egui::{FileExplorer, FindInFiles, FoundMatch, GotoAnything, GotoEvent, Keymap};
use rustext_syntax::LanguageRegistry;
use rustext_workspace::SymbolIndex;

use crate::editor_page::EditorPage;
use crate::shortcuts::{Request, ShortcutState, shortcut_requests};
use crate::theme_choice::ThemeChoice;

mod build;
mod session;
pub use session::STORAGE_KEY;

pub struct Documents {
    pub tabs: Vec<EditorPage>,
    pub active: usize,
    /// The folder opened, shown in the sidebar; dialogs start there.
    explorer: Option<FileExplorer>,
    languages: LanguageRegistry,
    /// The dirty tab waiting for Save, Discard or Cancel before it closes.
    closing: Option<usize>,
    shows_options: bool,
    shows_sidebar: bool,
    finder: GotoAnything,
    /// The tab shown when the finder opened, shown again when it is cancelled.
    active_before_finder: usize,
    /// The tab the finder opened to preview a file; it closes when the selection moves on.
    preview_tab: Option<usize>,
    find_in_files: FindInFiles,
    shows_find_in_files: bool,
    symbols: SymbolIndex,
    /// The symbol index being built, replacing `symbols` when it arrives.
    symbols_building: Option<Receiver<SymbolIndex>>,
    build: build::Build,
    status: String,
}

impl Documents {
    pub fn new(languages: &LanguageRegistry, tabs: Vec<EditorPage>, folder: Option<PathBuf>) -> Self {
        let mut documents = Self {
            tabs,
            active: 0,
            explorer: None,
            languages: languages.clone(),
            closing: None,
            shows_options: true,
            shows_sidebar: true,
            finder: GotoAnything::default(),
            active_before_finder: 0,
            preview_tab: None,
            find_in_files: FindInFiles::default(),
            shows_find_in_files: false,
            symbols: SymbolIndex::default(),
            symbols_building: None,
            build: build::Build::default(),
            status: String::new(),
        };
        if let Some(folder) = folder {
            documents.open_folder(&folder);
        }
        documents
    }

    fn open_folder(&mut self, folder: &Path) {
        self.explorer = Some(FileExplorer::new(folder));
        self.shows_sidebar = true;
        self.rescan();
    }

    /// Opens `path` in a new tab, or shows its tab when it is open already.
    pub fn open(&mut self, path: &Path, theme_choice: &ThemeChoice) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path() == Some(path)) {
            self.active = index;
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(content) => {
                let mut tab = EditorPage::new(&self.languages, theme_choice, String::new(), &content, None, false);
                tab.set_path(path.to_path_buf());
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                self.show_problems_in_active_tab();
            }
            Err(error) => self.status = format!("Cannot open {}: {error}", path.display()),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, theme_choice: &ThemeChoice, keymap: &Keymap) {
        self.receive_symbols(std::time::Duration::ZERO);
        let builds = self.receive_build(std::time::Duration::ZERO);
        if self.symbols_building.is_some() || builds {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let shortcut_state = ShortcutState {
            active: self.active,
            has_matches: self.find_in_files.has_results() || self.build.steps_problems(),
            defines_without_server: self.tabs.get(self.active).is_some_and(|tab| !tab.has_language_server()),
        };
        let mut requests = shortcut_requests(ui.ctx(), &shortcut_state);
        let dropped: Vec<PathBuf> = ui.ctx().input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .filter(|path| !path.as_os_str().is_empty())
                .collect()
        });
        for path in dropped {
            self.open(&path, theme_choice);
        }
        if ui.ctx().input(|input| input.events.contains(&egui::Event::WindowFocused(true))) {
            self.rescan();
        }

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                requests.extend(self.tab_bar(ui));
            });
        });
        self.sidebar(ui, theme_choice);
        self.build_panel(ui, theme_choice);
        self.find_in_files_panel(ui, theme_choice);
        for request in requests {
            self.handle(request, theme_choice);
        }
        let event = self.explorer.as_ref().and_then(|explorer| self.finder.show(ui, explorer.tree(), &self.symbols));
        if let Some(event) = event {
            self.goto(event, theme_choice);
        }
        self.close_dialog(ui.ctx());
        self.update_title(ui.ctx());

        match self.tabs.get_mut(self.active) {
            Some(tab) => tab.show(ui, theme_choice, keymap, self.shows_options),
            None => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label("Open a file (Ctrl+O), drop one here, or start a new one (Ctrl+N)")
                    });
                });
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, theme_choice: &ThemeChoice) {
        let active = self.tabs.get(self.active).and_then(EditorPage::path).map(Path::to_path_buf);
        let Some(explorer) = self.explorer.as_mut().filter(|_| self.shows_sidebar) else { return };
        let clicked = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| explorer.show(ui, active.as_deref()))
            .inner;
        if let Some(path) = clicked {
            self.open(&path, theme_choice);
        }
    }

    fn find_in_files_panel(&mut self, ui: &mut egui::Ui, theme_choice: &ThemeChoice) {
        if !self.shows_find_in_files {
            return;
        }
        let clicked = egui::Panel::bottom("find-in-files")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| {
                if ui.small_button("×").on_hover_text("Close").clicked() {
                    self.shows_find_in_files = false;
                }
                self.find_in_files.show(ui)
            })
            .inner;
        if let Some(found) = clicked {
            self.show_match(&found, theme_choice);
        }
    }

    /// Shows the Find in Files panel, `pattern` in it and searched for when given.
    pub fn find_in_files(&mut self, pattern: Option<&str>) {
        if self.explorer.is_none() {
            self.status = "Open a folder to find in its files (Ctrl+Shift+F)".into();
            return;
        }
        self.shows_find_in_files = true;
        self.build.shows_panel = false;
        self.find_in_files.focus(pattern);
    }

    fn show_match(&mut self, found: &FoundMatch, theme_choice: &ThemeChoice) {
        self.open(&found.path, theme_choice);
        if let Some(tab) = self.tabs.get_mut(self.active).filter(|tab| tab.path() == Some(found.path.as_path())) {
            tab.select_in_line(found.line, found.start_column, found.end_column);
        }
    }

    /// Takes the symbol index being built, if it is ready within `wait`.
    fn receive_symbols(&mut self, wait: std::time::Duration) {
        if let Some(symbols) = self.symbols_building.as_ref().and_then(|building| building.recv_timeout(wait).ok()) {
            self.symbols = symbols;
            self.symbols_building = None;
        }
    }

    /// Opens the finder over the folder's files, typed `typed`; `@` lists its definitions,
    /// waiting a little for the index when it is being built.
    pub fn find_file(&mut self, typed: &str) {
        if self.explorer.is_none() {
            self.status = "Open a folder to find its files (Ctrl+P)".into();
            return;
        }
        if typed.starts_with('@') {
            self.receive_symbols(std::time::Duration::from_secs(2));
        }
        self.active_before_finder = self.active;
        self.finder.open(typed);
    }

    /// Goes to the folder's definition of the word at the cursor; lists them when there are several.
    fn go_to_definition(&mut self, theme_choice: &ThemeChoice) {
        let Some(word) = self.tabs.get(self.active).and_then(EditorPage::word_at_cursor) else { return };
        let found: Vec<(PathBuf, rustext_core::Range)> = self
            .symbols
            .definitions_of(&word)
            .iter()
            .map(|definition| (definition.path.clone(), definition.range))
            .collect();
        match found.as_slice() {
            [] => self.status = format!("No definition of {word} in the folder"),
            [(path, range)] => {
                self.open(path, theme_choice);
                if let Some(tab) = self.tabs.get_mut(self.active).filter(|tab| tab.path() == Some(path.as_path())) {
                    tab.select_in_line(range.start.line, range.start.column, range.end.column);
                }
            }
            _ => self.find_file(&format!("@{word}")),
        }
    }

    fn goto(&mut self, event: GotoEvent, theme_choice: &ThemeChoice) {
        match event {
            GotoEvent::Preview { path, line } => {
                self.close_preview();
                let was_open = self.tabs.iter().any(|tab| tab.path() == Some(path.as_path()));
                self.open(&path, theme_choice);
                if !was_open && self.tabs.get(self.active).and_then(EditorPage::path) == Some(path.as_path()) {
                    self.preview_tab = Some(self.active);
                }
                self.go_to_line(line);
            }
            GotoEvent::Open { path, line } => {
                let previewed = self.preview_tab.and_then(|index| self.tabs.get(index)?.path());
                if previewed == Some(path.as_path()) {
                    self.preview_tab = None;
                } else {
                    self.close_preview();
                }
                self.open(&path, theme_choice);
                self.go_to_line(line);
            }
            GotoEvent::Cancel => {
                self.close_preview();
                self.active = self.active_before_finder.min(self.tabs.len().saturating_sub(1));
            }
        }
    }

    fn go_to_line(&mut self, line: Option<usize>) {
        if let (Some(line), Some(tab)) = (line, self.tabs.get_mut(self.active)) {
            tab.go_to_line(line);
        }
    }

    /// Closes the tab opened for a preview, unless it was edited meanwhile.
    fn close_preview(&mut self) {
        if let Some(index) =
            self.preview_tab.take().filter(|&index| self.tabs.get(index).is_some_and(|tab| !tab.is_dirty()))
        {
            self.close(index);
        }
    }

    fn rescan(&mut self) {
        if let Some(explorer) = &mut self.explorer {
            explorer.rescan();
            let tree = explorer.tree();
            let files: Vec<PathBuf> = tree.files().map(Path::to_path_buf).collect();
            self.find_in_files.index(tree.root(), files.clone());
            let (sender, receiver) = channel();
            let languages = self.languages.clone();
            std::thread::spawn(move || sender.send(SymbolIndex::build(&languages, files)));
            self.symbols_building = Some(receiver);
        }
    }

    fn folder(&self) -> Option<&Path> {
        self.explorer.as_ref().map(|explorer| explorer.tree().root())
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) -> Vec<Request> {
        let mut requests = Vec::new();
        ui.menu_button("File", |ui| {
            for (label, request) in [
                ("New (Ctrl+N)", Request::New),
                ("Open file… (Ctrl+O)", Request::Open),
                ("Open folder…", Request::OpenFolder),
                ("Save (Ctrl+S)", Request::Save),
                ("Save as… (Ctrl+Shift+S)", Request::SaveAs),
                ("Toggle sidebar (Ctrl+B)", Request::ToggleSidebar),
                ("Go to file… (Ctrl+P)", Request::GotoFile),
                ("Find in files… (Ctrl+Shift+F)", Request::FindInFiles),
                ("Go to symbol in folder… (Ctrl+Shift+R)", Request::GotoSymbol),
                ("Build (Ctrl+Shift+B)", Request::Build),
            ] {
                if ui.button(label).clicked() {
                    requests.push(request);
                }
            }
        });
        ui.toggle_value(&mut self.shows_options, "Options");
        ui.separator();
        for (index, tab) in self.tabs.iter().enumerate() {
            let label = format!("{}{}", tab.file_name(), if tab.is_dirty() { " ●" } else { "" });
            let response = ui.selectable_label(index == self.active, label);
            if response.clicked() {
                self.active = index;
            }
            if response.middle_clicked() || ui.small_button("×").on_hover_text("Close (Ctrl+W)").clicked() {
                requests.push(Request::Close(index));
            }
        }
        if !self.status.is_empty() {
            ui.separator();
            ui.label(&self.status);
        }
        requests
    }

    fn handle(&mut self, request: Request, theme_choice: &ThemeChoice) {
        match request {
            Request::New => {
                let tab = EditorPage::new(&self.languages, theme_choice, "untitled".into(), "", None, false);
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
            }
            Request::Open => {
                for path in self.dialog().pick_files().unwrap_or_default() {
                    self.open(&path, theme_choice);
                }
            }
            Request::OpenFolder => {
                if let Some(folder) = self.dialog().pick_folder() {
                    self.open_folder(&folder);
                }
            }
            Request::Save => self.save(false),
            Request::SaveAs => self.save(true),
            Request::ToggleSidebar => self.shows_sidebar = !self.shows_sidebar,
            Request::GotoFile => self.find_file(""),
            Request::FindInFiles => self.find_in_files(None),
            Request::GotoSymbol => self.find_file("@"),
            Request::GoToDefinition => self.go_to_definition(theme_choice),
            Request::Build => self.build(),
            Request::StepMatch(backwards) if self.build.steps_problems() => self.step_problem(backwards, theme_choice),
            Request::StepMatch(backwards) => {
                if let Some(found) = self.find_in_files.step(backwards) {
                    self.shows_find_in_files = true;
                    self.show_match(&found, theme_choice);
                }
            }
            Request::Close(index) => match self.tabs.get(index) {
                Some(tab) if tab.is_dirty() => self.closing = Some(index),
                Some(_) => self.close(index),
                None => {}
            },
        }
    }

    fn dialog(&self) -> rfd::FileDialog {
        let start = self.active_path_folder().or_else(|| self.folder().map(Path::to_path_buf));
        start.map_or_else(rfd::FileDialog::new, |folder| rfd::FileDialog::new().set_directory(folder))
    }

    fn active_path_folder(&self) -> Option<PathBuf> {
        self.tabs.get(self.active)?.path()?.parent().map(Path::to_path_buf)
    }

    /// Saves the active tab, asking where when it has no path yet or `asks_where`.
    fn save(&mut self, asks_where: bool) {
        let dialog = self.dialog();
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        if asks_where || tab.path().is_none() {
            let Some(path) = dialog.set_file_name(tab.file_name()).save_file() else { return };
            tab.set_path(path);
        }
        match tab.save() {
            Ok(()) => self.rescan(),
            Err(error) => self.status = format!("Cannot save {}: {error}", tab.file_name()),
        }
    }

    fn close(&mut self, index: usize) {
        self.tabs.remove(index);
        self.active = active_after_close(self.active, index, self.tabs.len());
    }

    /// Asks what to do with the changes of the dirty tab being closed.
    fn close_dialog(&mut self, ctx: &egui::Context) {
        let Some(index) = self.closing else { return };
        let name = self.tabs.get(index).map(|tab| tab.file_name().to_string()).unwrap_or_default();
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("close-dirty-tab")).show(ctx, |ui| {
            ui.label(format!("{name} has unsaved changes."));
            ui.horizontal(|ui| {
                choice = ["Save", "Discard", "Cancel"].into_iter().filter(|label| ui.button(*label).clicked()).last();
            });
        });
        match choice {
            Some("Save") => {
                self.active = index;
                self.save(false);
                if self.tabs.get(index).is_some_and(|tab| !tab.is_dirty()) {
                    self.close(index);
                }
                self.closing = None;
            }
            Some("Discard") => {
                self.close(index);
                self.closing = None;
            }
            Some(_) => self.closing = None,
            None => {}
        }
    }

    fn update_title(&self, ctx: &egui::Context) {
        let file = self.tabs.get(self.active).map(EditorPage::file_name);
        let folder = self.folder().and_then(Path::file_name).map(|name| name.to_string_lossy());
        let title = [file.map(str::to_string), folder.map(|name| name.to_string()), Some("rustext playground".into())]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" — ");
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }
}

/// The tab shown after closing tab `closed` of the tabs `active` was among, `remaining` left:
/// the same tab, or the one that took the closed one's place.
fn active_after_close(active: usize, closed: usize, remaining: usize) -> usize {
    let shifted = if closed < active { active - 1 } else { active };
    shifted.min(remaining.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_a_tab_before_the_active_one_keeps_the_active_tab() {
        assert_eq!(active_after_close(2, 0, 2), 1);
    }

    #[test]
    fn closing_the_active_tab_shows_the_next_one() {
        assert_eq!(active_after_close(1, 1, 2), 1);
    }

    #[test]
    fn closing_the_last_active_tab_shows_the_previous_one() {
        assert_eq!(active_after_close(2, 2, 2), 1);
    }

    #[test]
    fn opening_an_open_file_shows_its_tab() {
        let languages = LanguageRegistry::new();
        let path = std::env::temp_dir().join(format!("rustext-demo-{}.rs", std::process::id()));
        std::fs::write(&path, "fn main() {}\n").unwrap();
        let mut documents = Documents::new(&languages, Vec::new(), None);

        documents.open(&path, &ThemeChoice::Dark);
        documents.open(&path, &ThemeChoice::Dark);

        assert_eq!(documents.tabs.len(), 1);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn saving_writes_the_text_and_cleans_the_tab() {
        let languages = LanguageRegistry::new();
        let path = std::env::temp_dir().join(format!("rustext-demo-save-{}.txt", std::process::id()));
        let mut tab = EditorPage::new(&languages, &ThemeChoice::Dark, "untitled".into(), "a\r\nb", None, false);
        tab.set_path(path.clone());

        tab.save().unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\r\nb");
        assert!(!tab.is_dirty());
        std::fs::remove_file(&path).unwrap();
    }
}
