//! Opening and closing the find widget: Ctrl+F / Ctrl+H, and a host's toolbar buttons.

use rustext_core::EditorState;
use rustext_core::find;

use crate::code_editor::EditorView;

impl EditorView {
    /// Opens the find widget as Ctrl+F (Ctrl+H with `shows_replace`) does, for a host's toolbar:
    /// seeded with the selected text (one line) or the word at the cursor, the query field
    /// focused when the editor is next shown.
    pub fn open_find(&mut self, state: &EditorState, shows_replace: bool) {
        let text = state.text();
        let primary = state.selections().primary();
        let seed = if primary.is_empty() {
            rustext_core::cursors::word_range_at(text, &state.config, primary.head)
                .map(|(start, end)| text.slice(start, end))
        } else {
            Some(text.slice(primary.start(), primary.end())).filter(|selected| !selected.contains('\n'))
        };
        let spans_lines =
            !primary.is_empty() && text.line_of_offset(primary.start()) != text.line_of_offset(primary.end());
        let find = &mut self.find;
        if let Some(seed) = seed {
            find.query.pattern = if find.query.is_regex { find::escape(&seed) } else { seed };
        }
        // Monaco's `autoFindInSelection: 'multiline'`.
        find.scope = spans_lines.then(|| (primary.start(), primary.end()));
        find.is_open = true;
        find.is_replace_shown = shows_replace;
        find.focus_requested = true;
    }

    /// Closes the find widget, as Escape in it does.
    pub fn close_find(&mut self) {
        self.find.is_open = false;
        self.find.matches.clear();
        self.find.matches_key = None;
    }
}
