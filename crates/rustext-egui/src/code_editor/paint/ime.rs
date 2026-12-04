//! The `IMEOutput` that tells the platform where the IME window goes.
//!
//! Stock egui's `IMEOutput` holds the rectangles only. storytold's egui fork (GitCraft's) also
//! names the widget that owns the IME and a context generation, and has no constructor in
//! common with stock egui, so the `storytold-egui` feature switches to the fork's API.

use egui::output::IMEOutput;
use egui::{Id, Rect, Ui};

use crate::code_editor::CodeEditor;

impl CodeEditor<'_> {
    /// Tells the platform where the text area and the primary cursor are, in screen points.
    pub(super) fn send_ime_output(&self, ui: &Ui, editor_id: Id, rect: Rect, cursor_rect: Rect) {
        if let Some(ime) = self.ime_output(ui, editor_id, rect, cursor_rect) {
            ui.ctx().output_mut(|output| output.ime = Some(ime));
        }
    }

    #[cfg(not(feature = "storytold-egui"))]
    #[expect(clippy::unused_self, clippy::unnecessary_wraps, reason = "same signature as the fork's version")]
    fn ime_output(&self, _ui: &Ui, _editor_id: Id, rect: Rect, cursor_rect: Rect) -> Option<IMEOutput> {
        Some(IMEOutput { purpose: egui::IMEPurpose::Normal, rect, cursor_rect, should_interrupt_composition: false })
    }

    /// The fork's descriptor: the owner and context generation come from egui's
    /// `ImeContextTracker`, kept per editor in egui's memory, and the surrounding text is the
    /// primary cursor's line. Edits always report `ImeChangeCause::Other`, the conservative cause.
    #[cfg(feature = "storytold-egui")]
    fn ime_output(&self, ui: &Ui, editor_id: Id, rect: Rect, cursor_rect: Rect) -> Option<IMEOutput> {
        use std::sync::{Arc, Mutex, PoisonError};

        use egui::ime_context::{CommittedText, ImeContextTracker, ImeObservation, ImeTarget};

        let (line, cursor_byte, anchor_byte) = self.primary_line_with_byte_offsets();
        let ctx = ui.ctx();
        let viewport = ctx.viewport_id();
        let observation = ImeObservation::new(
            ctx.cumulative_frame_nr_for(viewport),
            ctx.cumulative_pass_nr_for(viewport),
            ImeTarget::new(editor_id, 0),
        )
        .committed(Some(CommittedText::new(&line, cursor_byte, anchor_byte)));

        let tracker = ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<Arc<Mutex<ImeContextTracker>>>(editor_id.with("ime_context")).clone()
        });
        let update = tracker.lock().unwrap_or_else(PoisonError::into_inner).observe(viewport, Some(observation))?;

        let mut ime = IMEOutput::new(update.owner, update.context_generation, update.purpose, rect, cursor_rect);
        ime.change_cause = update.change_cause;
        ime.surrounding_text = update.surrounding_text;
        Some(ime)
    }

    /// The primary cursor's line, with the UTF-8 byte offsets of the cursor and of the selection
    /// anchor in it. An anchor on another line is clamped to the line's start or end.
    #[cfg(feature = "storytold-egui")]
    fn primary_line_with_byte_offsets(&self) -> (String, usize, usize) {
        let text = self.state.text();
        let primary = self.state.selections().primary();
        let head = text.position(primary.head);
        let anchor = text.position(primary.anchor);
        let line = text.line_content(head.line);

        let byte_of_column = |column: usize| line.char_indices().nth(column).map_or(line.len(), |(byte, _)| byte);
        let cursor_byte = byte_of_column(head.column);
        let anchor_byte = match anchor.line.cmp(&head.line) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => byte_of_column(anchor.column),
            std::cmp::Ordering::Greater => line.len(),
        };
        (line, cursor_byte, anchor_byte)
    }
}
