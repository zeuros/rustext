//! Copy and cut: plain text to egui's clipboard, or plain text and coloured HTML to the host.

use egui::Ui;
use rustext_core::clipboard::{HtmlColors, copied_ranges, styled_html};
use rustext_core::{Command, Outcome};

use super::{CodeEditor, to_rgba};

impl CodeEditor<'_> {
    /// Runs a copy or cut. With `copy_with_syntax_highlighting` the clipboard is the host's:
    /// the plain text is in the outcome and the HTML in `EditorResponse::copied_html`.
    pub(super) fn copy(&mut self, ui: &Ui, outcome: &mut Outcome, command: Command) {
        let host_writes_clipboard = self.config.copy_with_syntax_highlighting;
        if host_writes_clipboard {
            self.copied_html = self.html_of_copy();
        }

        let result = self.state.execute(command);
        if let Some(clipboard) = &result.clipboard
            && !host_writes_clipboard
        {
            ui.ctx().copy_text(clipboard.text.clone());
        }
        *outcome = std::mem::take(outcome).merged(result);
    }

    /// What a copy takes as HTML colored by the styler, read before a cut deletes it.
    fn html_of_copy(&mut self) -> Option<String> {
        let copied = copied_ranges(&self.state.context())?;
        if copied.char_count() > self.config.copy_html_max_chars {
            return None;
        }

        let colors =
            HtmlColors { foreground: to_rgba(self.theme.foreground), background: to_rgba(self.theme.background) };
        Some(styled_html(self.state.text(), &copied.ranges, self.styler.as_deref_mut(), colors))
    }
}
