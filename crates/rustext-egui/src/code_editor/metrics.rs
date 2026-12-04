//! Sizes of one frame's layout: the font, the row height, the gutter's parts and the rects.

use egui::{FontFamily, FontId, Rect, Ui, pos2};

use super::{CodeEditor, LineNumbers};

const MINIMAP_WIDTH: f32 = 90.0;

/// Sizes of one frame's layout.
#[derive(Clone, Debug)]
pub(super) struct Metrics {
    pub(super) font_family: FontFamily,
    pub(super) font_size: f32,
    pub(super) row_height: f32,
    pub(super) char_width: f32,
    pub(super) glyph_margin_width: f32,
    pub(super) line_numbers_width: f32,
    pub(super) marker_width: f32,
    pub(super) fold_marker_width: f32,
    pub(super) gutter_width: f32,
    pub(super) text_rect: Rect,
    pub(super) scrollbar_rect: Rect,
    /// Empty (zero width) when the minimap is off.
    pub(super) minimap_rect: Rect,
}

impl Metrics {
    pub(super) fn font_id(&self) -> FontId {
        self.font_id_scaled(1.0)
    }

    /// The text's font at `scale` times its size (code lenses, end-of-line labels).
    pub(super) fn font_id_scaled(&self, scale: f32) -> FontId {
        FontId::new(self.font_size * scale, self.font_family.clone())
    }

    pub(super) fn full_rect(&self) -> Rect {
        Rect::from_min_max(
            pos2(self.text_rect.left() - self.gutter_width, self.text_rect.top()),
            self.scrollbar_rect.right_bottom(),
        )
    }

    pub(super) fn gutter_rect(&self) -> Rect {
        Rect::from_min_max(
            pos2(self.text_rect.left() - self.gutter_width, self.text_rect.top()),
            self.text_rect.left_bottom(),
        )
    }
}

impl CodeEditor<'_> {
    pub(super) fn metrics(&self, ui: &Ui, rect: Rect) -> Metrics {
        let font_size = (self.config.font_size + self.view.font_size_delta).clamp(6.0, 72.0);
        let font_id = FontId::new(font_size, self.config.font_family.clone());
        let (font_row_height, char_width) =
            ui.ctx().fonts_mut(|fonts| (fonts.row_height(&font_id), fonts.glyph_width(&font_id, 'M')));
        let row_height = (font_row_height * self.config.line_height_factor).round();
        let foreign_line_count = self.foreign.as_ref().map_or(0, |foreign| foreign.text.line_count());
        let digits = self.state.text().line_count().max(foreign_line_count).to_string().len().max(2) as f32;
        let line_numbers_width = match self.config.line_numbers {
            LineNumbers::Off => char_width,
            LineNumbers::On | LineNumbers::Relative => (digits + 2.0) * char_width,
        };
        let glyph_margin_width = if self.glyph_margin { row_height } else { 0.0 };
        let marker_width = if self.markers { char_width * 2.0 } else { 0.0 };
        let fold_marker_width = if self.folds() { char_width * 1.8 } else { 0.0 };
        let gutter_width = glyph_margin_width + line_numbers_width + marker_width + fold_marker_width + char_width;
        let scrollbar_rect =
            Rect::from_min_max(pos2(rect.right() - self.config.scrollbar_width, rect.top()), rect.right_bottom());
        let minimap_width = if self.config.minimap && self.display_layout.is_none() { MINIMAP_WIDTH } else { 0.0 };
        let minimap_rect = Rect::from_min_max(
            pos2(scrollbar_rect.left() - minimap_width, rect.top()),
            pos2(scrollbar_rect.left(), rect.bottom()),
        );
        let text_rect =
            Rect::from_min_max(pos2(rect.left() + gutter_width, rect.top()), pos2(minimap_rect.left(), rect.bottom()));
        Metrics {
            font_family: font_id.family,
            font_size,
            row_height,
            char_width,
            glyph_margin_width,
            line_numbers_width,
            marker_width,
            fold_marker_width,
            gutter_width,
            text_rect,
            scrollbar_rect,
            minimap_rect,
        }
    }
}
