//! A `CodeEditor` as one pane of a wider widget: a side of the diff editor, an input or the
//! result of the merge editor.

use egui::{Context, Rect, Ui, UiBuilder, Vec2};
use rustext_core::style::LineStyler;

use crate::code_editor::{CodeEditor, EditorResponse, EditorView};

impl<'a> CodeEditor<'a> {
    /// `styler` when there is one, for a host that may have been given none.
    pub fn optional_styler(self, styler: Option<&'a mut (dyn LineStyler + '_)>) -> Self {
        match styler {
            Some(styler) => self.styler(styler),
            None => self,
        }
    }

    /// Shows the editor in `rect` instead of the space left in `ui`.
    pub(crate) fn show_in(self, ui: &mut Ui, rect: Rect) -> EditorResponse {
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| self.show(ui)).inner
    }
}

/// Gives both views the widest line either has painted, so panes that scroll together can both
/// reach the end of the longer one's lines instead of the narrower pane clamping the shared offset.
pub(crate) fn share_scroll_width(first: &mut EditorView, second: &mut EditorView) {
    let widest_line_px = first.widest_line_px.max(second.widest_line_px);
    first.widest_line_px = widest_line_px;
    second.widest_line_px = widest_line_px;
}

/// Scrolls `follower` to `scrolled`'s offset when `scrolled` moved away from `shared_scroll`, the
/// offset both views had before showing, and asks for a repaint. Returns whether it moved.
pub(crate) fn follow_scroll(
    scrolled: &EditorView,
    follower: &mut EditorView,
    shared_scroll: Vec2,
    context: &Context,
) -> bool {
    let moved = scrolled.scroll_offset != shared_scroll;
    if moved {
        follower.scroll_offset = scrolled.scroll_offset;
        context.request_repaint();
    }
    moved
}
