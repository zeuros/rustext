//! The `IMEOutput` that tells the platform where the IME window goes.

use egui::output::IMEOutput;
use egui::{Rect, Ui};

/// Tells the platform where the text area and the primary cursor are, in screen points.
pub(super) fn send_ime_output(ui: &Ui, rect: Rect, cursor_rect: Rect) {
    let ime = IMEOutput { purpose: egui::IMEPurpose::Normal, rect, cursor_rect, should_interrupt_composition: false };
    ui.ctx().output_mut(|output| output.ime = Some(ime));
}
