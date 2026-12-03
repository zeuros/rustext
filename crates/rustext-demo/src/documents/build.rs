//! Sublime Text's build (Ctrl+Shift+B): the folder's or the active file's build runs in the
//! background, its problems are listed in a bottom panel and shown in the tabs of their files,
//! and F4 / Shift+F4 go through them.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use rustext_core::services::Severity;
use rustext_workspace::{BuildOutput, Problem};

use super::Documents;
use crate::theme_choice::ThemeChoice;

/// The last build and the one running.
#[derive(Default)]
pub struct Build {
    running: Option<(String, Receiver<std::io::Result<BuildOutput>>)>,
    last: Option<BuildOutput>,
    /// The problem F4 went to last.
    current: Option<usize>,
    pub shows_panel: bool,
}

impl Build {
    /// The panel is shown with problems in it: F4 goes through them.
    pub fn steps_problems(&self) -> bool {
        self.shows_panel && self.last.as_ref().is_some_and(|last| !last.problems.is_empty())
    }

    /// The problem after (or before, `backwards`) the one F4 went to last, wrapping around.
    fn step(&mut self, backwards: bool) -> Option<Problem> {
        let problems = &self.last.as_ref()?.problems;
        let count = problems.len();
        let next = match (self.current, backwards) {
            (None, false) => 0,
            (None, true) => count.checked_sub(1)?,
            (Some(current), false) => (current + 1) % count,
            (Some(current), true) => (current + count - 1) % count,
        };
        self.current = Some(next);
        problems.get(next).cloned()
    }

    fn problems_in(&self, path: &Path) -> Vec<Problem> {
        let Some(last) = &self.last else { return Vec::new() };
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        last.problems.iter().filter(|problem| problem.path == path).cloned().collect()
    }
}

impl Documents {
    /// Runs the build of the folder, or of the active file, in the background.
    pub fn build(&mut self) {
        let file = self.tabs.get(self.active).and_then(|tab| tab.path()).map(Path::to_path_buf);
        let Some(command) = rustext_workspace::build_command(self.folder(), file.as_deref()) else {
            self.status =
                "No build for this folder or file (Cargo.toml, tsconfig.json, Makefile, .py, .c, .ts, .rs)".into();
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active).filter(|tab| tab.is_dirty() && tab.path().is_some())
            && let Err(error) = tab.save()
        {
            self.status = format!("Cannot save {}: {error}", tab.file_name());
        }

        let command_line = std::iter::once(&command.program).chain(&command.arguments).cloned().collect::<Vec<_>>();
        let (sender, receiver) = channel();
        std::thread::spawn(move || sender.send(rustext_workspace::build::run(&command)));
        self.build.running = Some((command_line.join(" "), receiver));
        self.build.shows_panel = true;
        self.shows_find_in_files = false;
    }

    /// Takes the build's output when it ends within `wait`, and shows its problems in the open
    /// tabs; `true` while the build still runs.
    pub fn receive_build(&mut self, wait: std::time::Duration) -> bool {
        use std::sync::mpsc::RecvTimeoutError;
        let Some((command_line, receiver)) = &self.build.running else { return false };
        let received = match receiver.recv_timeout(wait) {
            Ok(received) => received,
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => Err(std::io::Error::other("the build stopped")),
        };
        let command_line = command_line.clone();
        self.build.running = None;

        match received {
            Ok(output) => self.build.last = Some(output),
            Err(error) => self.status = format!("Cannot run {command_line}: {error}"),
        }
        self.build.current = None;
        for index in 0..self.tabs.len() {
            let problems = self.tabs[index].path().map(|path| self.build.problems_in(path)).unwrap_or_default();
            self.tabs[index].set_problems(problems);
        }
        false
    }

    /// The problems of the last build in the tab just opened.
    pub(super) fn show_problems_in_active_tab(&mut self) {
        let problems = self.tabs.get(self.active).and_then(|tab| tab.path()).map(|path| self.build.problems_in(path));
        if let (Some(problems), Some(tab)) = (problems, self.tabs.get_mut(self.active)) {
            tab.set_problems(problems);
        }
    }

    /// Goes to the next problem (F4), or the previous one (Shift+F4).
    pub fn step_problem(&mut self, backwards: bool, theme_choice: &ThemeChoice) {
        if let Some(problem) = self.build.step(backwards) {
            self.show_problem(&problem, theme_choice);
        }
    }

    fn show_problem(&mut self, problem: &Problem, theme_choice: &ThemeChoice) {
        self.open(&problem.path, theme_choice);
        if let Some(tab) =
            self.tabs.get_mut(self.active).filter(|tab| tab.path().is_some_and(|path| same_file(path, &problem.path)))
        {
            tab.select_in_line(problem.line, problem.column, problem.column);
        }
    }

    pub(super) fn build_panel(&mut self, ui: &mut egui::Ui, theme_choice: &ThemeChoice) {
        if !self.build.shows_panel {
            return;
        }
        let folder = self.folder().map(Path::to_path_buf);
        let clicked = egui::Panel::bottom("build")
            .resizable(true)
            .default_size(200.0)
            .show(ui, |ui| self.build_panel_contents(ui, folder.as_deref()))
            .inner;
        if let Some(index) = clicked {
            self.build.current = Some(index);
            if let Some(problem) = self.build.last.as_ref().and_then(|last| last.problems.get(index)).cloned() {
                self.show_problem(&problem, theme_choice);
            }
        }
    }

    /// The build's summary, its problems (the index of the one clicked) and its output.
    fn build_panel_contents(&mut self, ui: &mut egui::Ui, folder: Option<&Path>) -> Option<usize> {
        ui.horizontal(|ui| {
            if ui.small_button("×").on_hover_text("Close").clicked() {
                self.build.shows_panel = false;
            }
            match (&self.build.running, &self.build.last) {
                (Some((command_line, _)), _) => {
                    ui.spinner();
                    ui.label(format!("{command_line}…"));
                }
                (None, Some(last)) => {
                    ui.label(summary(last));
                }
                (None, None) => {}
            }
        });
        let last = self.build.last.as_ref()?;
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, problem) in last.problems.iter().enumerate() {
                let path = folder.and_then(|folder| problem.path.strip_prefix(folder).ok()).unwrap_or(&problem.path);
                let label =
                    format!("{}:{}:{}: {}", path.display(), problem.line + 1, problem.column + 1, problem.message);
                let color = match problem.severity {
                    Severity::Error => ui.visuals().error_fg_color,
                    _ => ui.visuals().warn_fg_color,
                };
                let is_current = self.build.current == Some(index);
                let text = egui::RichText::new(label).monospace();
                let text = if is_current { text } else { text.color(color) };
                if ui.selectable_label(is_current, text).clicked() {
                    clicked = Some(index);
                }
            }
            egui::CollapsingHeader::new("Output").default_open(last.problems.is_empty()).show(ui, |ui| {
                ui.label(egui::RichText::new(&last.output).monospace());
            });
        });
        clicked
    }
}

fn summary(output: &BuildOutput) -> String {
    let errors = output.problems.iter().filter(|problem| problem.severity == Severity::Error).count();
    let warnings = output.problems.len() - errors;
    let outcome = if output.succeeded { "finished" } else { "failed" };
    format!("{}: {outcome}, {errors} error(s), {warnings} warning(s) (F4 / Shift+F4)", output.command_line)
}

fn same_file(left: &Path, right: &Path) -> bool {
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| PathBuf::from(path));
    canonical(left) == canonical(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(path: &Path, line: usize) -> Problem {
        Problem { path: path.to_path_buf(), line, column: 2, severity: Severity::Error, message: "broken".into() }
    }

    fn documents_after_build(problems: Vec<Problem>) -> Documents {
        let mut documents = Documents::new(&rustext_syntax::LanguageRegistry::new(), Vec::new(), None);
        documents.build.last =
            Some(BuildOutput { command_line: "make".into(), output: String::new(), succeeded: false, problems });
        documents.build.shows_panel = true;
        documents
    }

    #[test]
    fn f4_opens_the_file_of_the_next_problem_at_its_place() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("main.c").canonicalize().unwrap_or_else(|_| folder.path().join("main.c"));
        std::fs::write(&path, "int a;\nint b;\n").unwrap();
        let mut documents = documents_after_build(vec![problem(&path, 0), problem(&path, 1)]);

        documents.step_problem(false, &ThemeChoice::Dark);
        documents.step_problem(false, &ThemeChoice::Dark);

        let tab = &documents.tabs[documents.active];
        assert_eq!(tab.path(), Some(path.as_path()));
        let cursor = "int a;\n".len() + 2;
        assert_eq!(tab.tab_session().unwrap().selections, [(cursor, cursor)]);
    }

    #[test]
    fn shift_f4_wraps_around_to_the_last_problem() {
        let mut build = documents_after_build(vec![problem(Path::new("/a.c"), 0), problem(Path::new("/a.c"), 7)]).build;

        assert_eq!(build.step(true).map(|problem| problem.line), Some(7));
    }

    #[test]
    fn a_file_opened_after_the_build_shows_its_problems() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("main.c");
        std::fs::write(&path, "int a;\n").unwrap();
        let mut documents = documents_after_build(vec![problem(&path, 0)]);

        documents.open(&path, &ThemeChoice::Dark);

        assert_eq!(documents.tabs[0].problems().len(), 1);
    }
}
