//! A tab's part of the session: its file, selections, folds and scroll.

use rustext_core::{Command, Selection, Selections};
use rustext_workspace::TabSession;

use super::EditorPage;

impl EditorPage {
    /// What the tab shows, when it has a file.
    pub fn tab_session(&self) -> Option<TabSession> {
        Some(TabSession {
            path: self.path.clone()?,
            selections: self.state.selections().iter().map(|selection| (selection.anchor, selection.head)).collect(),
            folded_header_lines: self.view.folds.folded_header_lines(),
            scroll_offset_px: (self.view.scroll_offset.x, self.view.scroll_offset.y),
        })
    }

    /// Shows what `session` saved; selections past the end of the text are clamped to it.
    pub fn restore(&mut self, session: &TabSession) {
        let char_count = self.state.text().len_chars();
        let selections: Vec<Selection> = session
            .selections
            .iter()
            .map(|&(anchor, head)| Selection::new(anchor.min(char_count), head.min(char_count)))
            .collect();
        if !selections.is_empty() {
            self.state.execute(Command::SetSelections(Selections::new(selections, 0)));
        }

        for &header_line in &session.folded_header_lines {
            self.view.folds.fold_line(header_line);
        }
        self.view.scroll_offset = eframe::egui::vec2(session.scroll_offset_px.0, session.scroll_offset_px.1);
    }
}
