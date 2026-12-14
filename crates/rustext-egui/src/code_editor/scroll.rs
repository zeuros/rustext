//! Scrolling: the content's extent, the scrollbars' thumbs, and revealing the cursor.

use egui::{Rect, Ui, pos2, vec2};

use super::{CodeEditor, Metrics};

impl CodeEditor<'_> {
    pub(super) fn content_height(&self, metrics: &Metrics) -> f32 {
        self.row_count() as f32 * metrics.row_height + self.config.padding_top
    }

    pub(super) fn max_scroll_y(&self, metrics: &Metrics) -> f32 {
        let content_height = self.content_height(metrics);
        if self.config.scroll_beyond_last_line {
            (content_height - metrics.row_height).max(0.0)
        } else {
            (content_height - metrics.text_rect.height()).max(0.0)
        }
    }

    pub(super) fn max_scroll_x(&self, metrics: &Metrics) -> f32 {
        if self.view.wraps.is_wrapping() {
            return 0.0;
        }
        (self.view.widest_line_px + metrics.char_width * 4.0 - metrics.text_rect.width()).max(0.0)
    }

    /// The horizontal scrollbar's track: a strip over the bottom of the text, when lines overflow.
    pub(super) fn horizontal_scrollbar_track(&self, metrics: &Metrics) -> Option<Rect> {
        const HEIGHT: f32 = 10.0;
        (self.max_scroll_x(metrics) > 0.0).then(|| {
            Rect::from_min_max(
                pos2(metrics.text_rect.left(), metrics.text_rect.bottom() - HEIGHT),
                metrics.text_rect.right_bottom(),
            )
        })
    }

    pub(super) fn horizontal_scrollbar_thumb(&self, metrics: &Metrics) -> Option<Rect> {
        let track = self.horizontal_scrollbar_track(metrics)?;
        let content_width = self.max_scroll_x(metrics) + metrics.text_rect.width();
        let thumb_width = (track.width() * metrics.text_rect.width() / content_width)
            .clamp(20.0_f32.min(track.width()), track.width());
        let fraction = self.view.scroll_offset.x / self.max_scroll_x(metrics);
        let left = track.left() + fraction * (track.width() - thumb_width);
        Some(Rect::from_min_size(pos2(left, track.top()), vec2(thumb_width, track.height())))
    }

    pub(super) fn clamp_scroll(&mut self, metrics: &Metrics) {
        let max_scroll_x = self.max_scroll_x(metrics);
        self.view.scroll_offset.x = self.view.scroll_offset.x.clamp(0.0, max_scroll_x);
        self.view.scroll_offset.y = self.view.scroll_offset.y.clamp(0.0, self.max_scroll_y(metrics));
    }

    pub(super) fn reveal_primary_cursor(&mut self, ui: &Ui, metrics: &Metrics) {
        let text = self.state.text().clone();
        let head = text.position(self.state.selections().primary().head);
        let margin = self.config.cursor_surrounding_lines as f32 * metrics.row_height;
        let cursor_top =
            self.config.padding_top + self.row_of_position(head.line, head.column) as f32 * metrics.row_height;
        let viewport_height = metrics.text_rect.height();
        let top_limit = cursor_top - margin;
        let bottom_limit = cursor_top + metrics.row_height + margin - viewport_height;
        let is_off_screen = self.view.scroll_offset.y > cursor_top
            || self.view.scroll_offset.y < cursor_top + metrics.row_height - viewport_height;
        if self.view.center_revealed_cursor && is_off_screen {
            self.view.scroll_offset.y = (cursor_top - (viewport_height - metrics.row_height) / 2.0).max(0.0);
        } else if self.view.scroll_offset.y > top_limit {
            self.view.scroll_offset.y = top_limit.max(0.0);
        } else if self.view.scroll_offset.y < bottom_limit {
            self.view.scroll_offset.y = bottom_limit;
        }

        let layout = self.layout_line(ui, metrics, head.line);
        let cursor_x = layout.x_of_column(head.column);
        self.view.widest_line_px = self.view.widest_line_px.max(layout.width());
        let horizontal_margin = metrics.char_width * 4.0;
        let viewport_width = metrics.text_rect.width();
        if cursor_x - self.view.scroll_offset.x < horizontal_margin.min(cursor_x) {
            self.view.scroll_offset.x = (cursor_x - horizontal_margin).max(0.0);
        } else if cursor_x - self.view.scroll_offset.x > viewport_width - horizontal_margin {
            self.view.scroll_offset.x = cursor_x - viewport_width + horizontal_margin;
        }
    }

    pub(super) fn scrollbar_thumb(&self, metrics: &Metrics) -> Rect {
        let track = metrics.scrollbar_rect;
        let total_height = self.max_scroll_y(metrics) + metrics.text_rect.height();
        let thumb_height = (track.height() * metrics.text_rect.height() / total_height)
            .clamp(20.0_f32.min(track.height()), track.height());
        let fraction =
            if self.max_scroll_y(metrics) > 0.0 { self.view.scroll_offset.y / self.max_scroll_y(metrics) } else { 0.0 };
        let top = track.top() + fraction * (track.height() - thumb_height);
        Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), thumb_height))
    }
}
