//! The notice above a diff whose unchanged lines changed their line ending (D51): said once, in a
//! row styled like the code lenses, instead of on every line.

use egui::{Align2, FontId, Rect, Sense, Ui, pos2};

use super::DiffEditor;
use crate::code_editor::code_lens::CODE_LENS_FONT_SCALE;

impl DiffEditor<'_> {
    /// Shows the diff's `line_ending_change`, if any, in a row across the top of `rect`, and
    /// returns the rest of `rect` for the editors.
    pub(super) fn show_line_ending_notice(&self, ui: &mut Ui, rect: Rect) -> Rect {
        let Some(change) = self.document.diff.line_ending_change else { return rect };

        let font_size = (self.view_config.font_size + self.document.new_view.font_size_delta).clamp(6.0, 72.0);
        let editor_font = FontId::monospace(font_size);
        let (font_row_height, char_width) =
            ui.ctx().fonts_mut(|fonts| (fonts.row_height(&editor_font), fonts.glyph_width(&editor_font, 'M')));
        let row_height = (font_row_height * self.view_config.line_height_factor).round();
        let (notice_rect, rest) = rect.split_top_bottom_at_y(rect.top() + row_height);

        let label = change.label();
        let response = ui.interact(notice_rect, ui.make_persistent_id("rustext-diff-line-endings"), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        let painter = ui.painter_at(notice_rect);
        painter.rect_filled(notice_rect, 0.0, self.theme.widget_background);
        let label_position = pos2(notice_rect.left() + char_width, notice_rect.center().y);
        let font_id = FontId::monospace(font_size * CODE_LENS_FONT_SCALE);
        painter.text(label_position, Align2::LEFT_CENTER, label, font_id, self.theme.line_number);
        rest
    }
}
