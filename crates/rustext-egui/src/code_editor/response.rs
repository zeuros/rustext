//! What a `CodeEditor` reports after a frame (DECISIONS D10).

use egui::Response;
use rustext_core::Outcome;
use rustext_core::services::Location;

use super::MouseTarget;
use crate::keymap::Action;

pub struct EditorResponse {
    pub response: Response,
    pub outcome: Outcome,
    /// What the primary button was pressed on this frame.
    pub pressed: Option<MouseTarget>,
    pub hovered: Option<MouseTarget>,
    /// An action the widget doesn't handle itself (find, go to line, folding…), for the
    /// application or a wrapping widget.
    pub unhandled_actions: Vec<Action>,
    /// The index (in the slice given to `code_lenses`) of the code lens clicked this frame.
    pub clicked_code_lens: Option<usize>,
    /// A command of the language services the user asked for (a click on one of their code
    /// lenses): the application runs it.
    pub service_command: Option<rustext_core::services::ServiceCommand>,
    /// A definition or reference in another document the user went to: the application opens
    /// it (the editor shows one document).
    pub open_request: Option<Location>,
    /// The copied text as coloured HTML, on the frame of a copy or cut with
    /// `ViewConfig::copy_with_syntax_highlighting`: the host puts it on the clipboard next to
    /// `outcome.clipboard`'s plain text. `None` past `ViewConfig::copy_html_max_chars`.
    pub copied_html: Option<String>,
}
