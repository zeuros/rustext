//! The playground's merge page: a three-way merge with conflicts to resolve.

use eframe::egui;
use rustext_diff::{DEFAULT_CONFLICT_MARKER_SIZE, parse_conflict_markers};
use rustext_egui::{Keymap, MergeDocument, MergeEditor, ViewConfig};
use rustext_syntax::{LanguageRegistry, SyntaxHighlighter};

use crate::theme_choice::ThemeChoice;

const BASE: &str = "fn greet(name: &str) -> String {
    format!(\"Hello, {name}\")
}

fn main() {
    let names = [\"Ada\", \"Grace\"];
    for name in names {
        println!(\"{}\", greet(name));
    }
}
";

const OURS: &str = "fn greet(name: &str) -> String {
    format!(\"Hello, {name}!\")
}

fn main() {
    let names = [\"Ada\", \"Grace\", \"Linus\"];
    for name in names {
        println!(\"{}\", greet(name));
    }
}
";

const THEIRS: &str = "/// Greets someone politely.
fn greet(name: &str) -> String {
    format!(\"Good morning, {name}\")
}

fn main() {
    let names = [\"Ada\", \"Grace\"];
    for name in names {
        println!(\"{}\", greet(name));
    }
    println!(\"done\");
}
";

pub struct MergePage {
    document: MergeDocument,
    labels: (String, String),
    view_config: ViewConfig,
    highlighters: [SyntaxHighlighter; 3],
    highlighted_theme: ThemeChoice,
}

impl MergePage {
    /// The sample merge, or `conflicted_file` (its path and content) read from its conflict
    /// markers; a file whose markers don't parse falls back to the sample, with the reason on
    /// stderr.
    pub fn new(
        languages: &LanguageRegistry,
        theme_choice: &ThemeChoice,
        conflicted_file: Option<(String, String)>,
    ) -> Self {
        let marked = conflicted_file.as_ref().and_then(|(path, content)| {
            parse_conflict_markers(content, DEFAULT_CONFLICT_MARKER_SIZE)
                .inspect_err(|error| eprintln!("{path}: {error}"))
                .ok()
        });
        let (document, labels) = match marked {
            Some(marked) => {
                let labels = marked.labels.first().map_or_else(
                    || ("Ours".to_string(), "Theirs".to_string()),
                    |labels| (format!("Ours: {}", labels.ours), format!("Theirs: {}", labels.theirs)),
                );
                (MergeDocument::with_regions(marked.input, marked.regions), labels)
            }
            None => (
                MergeDocument::new(BASE, OURS, THEIRS),
                ("Ours: HEAD (main)".to_string(), "Theirs: feature/polite-greeting".to_string()),
            ),
        };
        let file_name = conflicted_file.as_ref().map_or("main.rs", |(path, _)| path.as_str());
        let language = languages.detect(file_name, "");
        let highlighter = || SyntaxHighlighter::new(languages, language.clone(), theme_choice.syntax_theme());
        Self {
            document,
            labels,
            view_config: ViewConfig::default(),
            highlighters: [highlighter(), highlighter(), highlighter()],
            highlighted_theme: *theme_choice,
        }
    }

    pub fn show_minimap(&mut self) {
        self.view_config.minimap = true;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, theme_choice: &ThemeChoice, keymap: &Keymap) {
        if self.highlighted_theme != *theme_choice {
            for highlighter in &mut self.highlighters {
                highlighter.set_theme(theme_choice.syntax_theme());
            }
            self.highlighted_theme = *theme_choice;
        }
        let theme = theme_choice.theme();
        egui::CentralPanel::default().show(ui, |ui| {
            let [ours, theirs, result] = &mut self.highlighters;
            MergeEditor::new(&mut self.document, &self.view_config, &theme, keymap)
                .labels(&self.labels.0, &self.labels.1)
                .stylers([ours, theirs, result])
                .show(ui);
        });
    }
}
