//! A tab's problems from the last build, shown as diagnostics.

use rustext_core::decoration::Decoration;
use rustext_workspace::Problem;

use super::EditorPage;

impl EditorPage {
    /// Shows `problems`, the last build's in this tab's file.
    pub fn set_problems(&mut self, problems: Vec<Problem>) {
        self.problems = problems;
    }

    #[cfg(test)]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Each problem underlines the word at its column, else what is there up to a space.
    pub(super) fn problem_decorations(&self, theme: &rustext_egui::EditorTheme) -> Vec<Decoration> {
        let text = self.state.text();
        self.problems
            .iter()
            .filter(|problem| problem.line < text.line_count())
            .map(|problem| {
                let line_start = text.line_start(problem.line);
                let line_end = text.line_content_end(problem.line);
                let start = (line_start + problem.column).min(line_end);
                let is_word = |character: &char| character.is_alphanumeric() || *character == '_';
                let starts_a_word = text.chars_from(start).next().is_some_and(|character| is_word(&character));
                let word_length = text
                    .chars_from(start)
                    .take(line_end - start)
                    .take_while(|character| if starts_a_word { is_word(character) } else { !character.is_whitespace() })
                    .count();
                let end = (start + word_length.max(1)).min(line_end.max(start + 1)).min(text.len_chars());
                rustext_egui::diagnostic(start, end, problem.severity, problem.message.clone(), theme)
            })
            .collect()
    }
}
