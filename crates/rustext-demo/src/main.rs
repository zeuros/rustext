//! The rustext playground: the editor and the diff editor with their options on the side, like
//! Monaco's playground.
//!
//! `rustext-demo [file|folder]` opens a file or a folder; without one, the last session comes
//! back (the folder, the file tabs with their selections, folds and scroll), or a sample; the
//! editor page has tabs, and Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S / Ctrl+W as in Sublime;
//! `rustext-demo --diff <old> <new>` opens a diff; `--page diff` starts on the diff page;
//! `--inline` shows the diff inline; `--find <pattern>` opens the find widget; `--goto <typed>`
//! opens Goto Anything (Ctrl+P) over the folder given; `--find-in-files <pattern>` searches it
//! (Ctrl+Shift+F); `--build` runs its build (Ctrl+Shift+B), waiting for its end, and goes to its first problem;
//! `--showcase` folds a block, shows whitespace and puts the cursor on a bracket; `--blame`
//! turns the blame demo on; `--code-lens` the code lens demo; `--bracket-guides` shows the
//! bracket pair guide of a cursor inside a loop; `--wrap <columns>` wraps lines (diffs too);
//! `--complete` opens the completion list; `--scroll <lines>` scrolls down;
//! `--minimap` shows the minimap; `--lsp "<server command>"` uses a language server.

mod diff_page;
mod documents;
mod editor_page;
mod merge_page;
mod rich_clipboard;
mod shortcuts;
mod theme_choice;

use eframe::egui;
use rustext_egui::Keymap;
use rustext_syntax::LanguageRegistry;

use crate::diff_page::DiffPage;
use crate::documents::Documents;
use crate::editor_page::EditorPage;
use crate::merge_page::MergePage;
use crate::theme_choice::ThemeChoice;

const SAMPLE: &str = include_str!("../samples/sample.rs");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Editor,
    Diff,
    Merge,
}

struct Playground {
    page: Page,
    theme_choice: ThemeChoice,
    keymap: Keymap,
    documents: Documents,
    diff_page: DiffPage,
    merge_page: MergePage,
}

impl eframe::App for Playground {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let theme = self.theme_choice.theme();
        ui.ctx().set_visuals(if theme.is_dark { egui::Visuals::dark() } else { egui::Visuals::light() });

        egui::Panel::top("pages").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.page, Page::Editor, "Editor");
                ui.selectable_value(&mut self.page, Page::Diff, "Diff");
                ui.selectable_value(&mut self.page, Page::Merge, "Merge");
                ui.separator();
                self.theme_choice.combo_box(ui);
            });
        });
        match self.page {
            Page::Editor => self.documents.show(ui, &self.theme_choice, &self.keymap),
            Page::Diff => self.diff_page.show(ui, &self.theme_choice, &self.keymap),
            Page::Merge => self.merge_page.show(ui, &self.theme_choice, &self.keymap),
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(documents::STORAGE_KEY, self.documents.session().to_text());
    }
}

#[expect(clippy::struct_excessive_bools, reason = "predates the complexity lints (D28)")]
struct Arguments {
    file: Option<String>,
    diff_files: Option<(String, String)>,
    /// A file with conflict markers for the merge page.
    merge_file: Option<String>,
    page: Page,
    inline: bool,
    find: Option<String>,
    goto: Option<String>,
    find_in_files: Option<String>,
    build: bool,
    showcase: bool,
    blame: bool,
    code_lens: bool,
    bracket_guides: bool,
    wrap_columns: Option<usize>,
    complete: bool,
    scroll_lines: Option<usize>,
    minimap: bool,
    language_server: Option<String>,
}

fn parse_arguments() -> Arguments {
    let mut arguments = Arguments {
        file: None,
        diff_files: None,
        merge_file: None,
        page: Page::Editor,
        inline: false,
        find: None,
        goto: None,
        find_in_files: None,
        build: false,
        showcase: false,
        blame: false,
        code_lens: false,
        bracket_guides: false,
        wrap_columns: None,
        complete: false,
        scroll_lines: None,
        minimap: false,
        language_server: None,
    };
    let mut raw = std::env::args().skip(1);
    while let Some(argument) = raw.next() {
        match argument.as_str() {
            "--diff" => {
                if let (Some(old), Some(new)) = (raw.next(), raw.next()) {
                    arguments.diff_files = Some((old, new));
                    arguments.page = Page::Diff;
                }
            }
            "--merge" => {
                arguments.merge_file = raw.next();
                arguments.page = Page::Merge;
            }
            "--find" => arguments.find = raw.next(),
            "--goto" => arguments.goto = raw.next(),
            "--find-in-files" => arguments.find_in_files = raw.next(),
            "--build" => arguments.build = true,
            "--showcase" => arguments.showcase = true,
            "--blame" => arguments.blame = true,
            "--code-lens" => arguments.code_lens = true,
            "--bracket-guides" => arguments.bracket_guides = true,
            "--complete" => arguments.complete = true,
            "--minimap" => arguments.minimap = true,
            "--lsp" => arguments.language_server = raw.next(),
            "--scroll" => arguments.scroll_lines = raw.next().and_then(|lines| lines.parse().ok()),
            "--wrap" => arguments.wrap_columns = raw.next().and_then(|columns| columns.parse().ok()),
            "--inline" => {
                arguments.inline = true;
                arguments.page = Page::Diff;
            }
            "--page" => match raw.next().as_deref() {
                Some("diff") => arguments.page = Page::Diff,
                Some("merge") => arguments.page = Page::Merge,
                _ => {}
            },
            _ => arguments.file = Some(argument),
        }
    }
    arguments
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| format!("Cannot read {path}: {error}"))
}

#[expect(clippy::too_many_lines, reason = "predates the complexity lints (D28)")]
fn main() -> eframe::Result {
    let arguments = parse_arguments();
    let folder = arguments.file.as_ref().map(std::path::PathBuf::from).filter(|path| path.is_dir());
    let (file_name, content) = match &arguments.file {
        Some(path) if folder.is_none() => (path.clone(), read(path)),
        _ => ("sample.rs".to_string(), SAMPLE.to_string()),
    };
    let (diff_file_name, old_content, new_content) = match &arguments.diff_files {
        Some((old_path, new_path)) => (new_path.clone(), read(old_path), read(new_path)),
        None => ("sample.rs".to_string(), SAMPLE.to_string(), diff_page::edited_sample(SAMPLE)),
    };
    let merge_file = arguments.merge_file.as_ref().map(|path| (path.clone(), read(path)));
    let renderer = if std::env::var("RUSTEXT_RENDERER").as_deref() == Ok("wgpu") {
        eframe::Renderer::Wgpu
    } else {
        eframe::Renderer::Glow
    };
    let options = eframe::NativeOptions {
        renderer,
        viewport: egui::ViewportBuilder::default().with_inner_size([1300.0, 800.0]).with_title("rustext playground"),
        ..Default::default()
    };
    eframe::run_native(
        "rustext playground",
        options,
        Box::new(move |creation_context| {
            creation_context.egui_ctx.options_mut(|options| options.zoom_with_keyboard = false);
            let languages = LanguageRegistry::new();
            let theme_choice = ThemeChoice::Dark;
            Ok(Box::new(Playground {
                page: arguments.page,
                documents: {
                    let mut editor_page = EditorPage::new(
                        &languages,
                        &theme_choice,
                        file_name,
                        &content,
                        arguments.find,
                        arguments.showcase,
                    );
                    editor_page.shows_blame = arguments.blame;
                    editor_page.shows_code_lenses = arguments.code_lens;
                    if arguments.bracket_guides {
                        editor_page.show_bracket_guides_at(rustext_core::Position::new(8, 8));
                    }
                    if let Some(lines) = arguments.scroll_lines {
                        editor_page.scroll_to_line(lines);
                    }
                    if let Some(command_line) = &arguments.language_server {
                        editor_page.use_language_server(command_line);
                    }
                    if arguments.minimap {
                        editor_page.show_minimap();
                    }
                    if arguments.complete {
                        editor_page.open_completion_after(30, "shapes.it");
                    }
                    if let Some(columns) = arguments.wrap_columns {
                        editor_page.set_word_wrap(rustext_egui::code_editor::WordWrap::Column(columns));
                    }
                    if let Some(path) = arguments.file.as_ref().filter(|_| folder.is_none()) {
                        editor_page.set_path(std::path::PathBuf::from(path));
                    }
                    let saved = creation_context
                        .storage
                        .filter(|_| arguments.file.is_none())
                        .and_then(|storage| storage.get_string(documents::STORAGE_KEY))
                        .and_then(|text| rustext_workspace::Session::parse(&text))
                        .filter(|session| session.folder.is_some() || !session.tabs.is_empty());
                    let mut documents = match saved {
                        Some(session) => Documents::restored(&languages, &theme_choice, &session),
                        None => Documents::new(&languages, vec![editor_page], folder),
                    };
                    if let Some(typed) = &arguments.goto {
                        documents.find_file(typed);
                    }
                    if let Some(pattern) = &arguments.find_in_files {
                        documents.find_in_files(Some(pattern));
                    }
                    if arguments.build {
                        documents.build();
                        documents.receive_build(std::time::Duration::from_secs(120));
                        documents.step_problem(false, &theme_choice);
                    }
                    documents
                },
                diff_page: {
                    let mut diff_page = DiffPage::new(
                        &languages,
                        &theme_choice,
                        diff_file_name,
                        &old_content,
                        &new_content,
                        arguments.inline,
                    );
                    if let Some(columns) = arguments.wrap_columns {
                        diff_page.set_word_wrap(rustext_egui::code_editor::WordWrap::Column(columns));
                    }
                    if arguments.minimap {
                        diff_page.show_minimap();
                    }
                    diff_page
                },
                merge_page: {
                    let mut merge_page = MergePage::new(&languages, &theme_choice, merge_file);
                    if arguments.minimap {
                        merge_page.show_minimap();
                    }
                    merge_page
                },
                theme_choice,
                keymap: Keymap::vscode(),
            }))
        }),
    )
}
