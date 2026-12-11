//! Display rows: what each row shows (a line, a wrapped segment, a foreign line, padding…), under
//! the given layout, the folding one or one row per line, and where rows are on screen.

use rustext_core::display::{DisplayLayout, RowContent};
use rustext_core::style::Rgba;

use super::{CodeEditor, Metrics, WordWrap};

impl CodeEditor<'_> {
    /// The rows painted: the application's layout, else the folding one, else one per line.
    pub(super) fn layout(&self) -> Option<&DisplayLayout> {
        self.display_layout.or(self.view.folds.layout.as_ref())
    }

    pub(super) fn row_count(&self) -> usize {
        self.layout().map_or(self.state.text().line_count(), DisplayLayout::row_count)
    }

    pub(super) fn row_content(&self, row: usize) -> RowContent {
        match self.layout() {
            Some(display_layout) => {
                display_layout.row(row).map_or(RowContent::Padding, |display_row| display_row.content)
            }
            None => RowContent::Line(row),
        }
    }

    pub(super) fn row_style(&self, row: usize) -> (Option<Rgba>, Option<char>) {
        self.layout()
            .and_then(|display_layout| display_layout.row(row))
            .map_or((None, None), |display_row| (display_row.background, display_row.marker))
    }

    pub(super) fn row_of_line(&self, line: usize) -> usize {
        self.layout().map_or(line, |display_layout| display_layout.row_of_line(line))
    }

    /// The line and columns a row paints: `None` for rows that don't show the editor's text.
    pub(super) fn row_segment(&self, row: usize) -> Option<(usize, usize, usize)> {
        let (line, start_column) = match self.row_content(row) {
            RowContent::Line(line) => (line, 0),
            RowContent::Wrapped { line, start_column } => (line, start_column),
            _ => return None,
        };
        let end_column =
            self.view.wraps.points(line).iter().copied().find(|&point| point > start_column).unwrap_or(usize::MAX);
        Some((line, start_column, end_column))
    }

    /// The row showing column `column` of `line` (the later row at a wrap point).
    pub(super) fn row_of_position(&self, line: usize, column: usize) -> usize {
        let segment_index = self.view.wraps.points(line).iter().take_while(|&&point| point <= column).count();
        self.row_of_line(line) + segment_index
    }

    /// Headers to pin at the top: those enclosing the line under the pinned area, scrolled
    /// above their place in it.
    pub(super) fn compute_sticky_lines(&self, metrics: &Metrics) -> Vec<usize> {
        const MAX_SCANNED_LINES: usize = 10_000;
        if !self.config.sticky_scroll || self.display_layout.is_some() || self.view.scroll_offset.y <= 0.0 {
            return Vec::new();
        }
        let (text, indentation, max_lines) =
            (self.state.text(), &self.state.config.indentation, self.config.sticky_scroll_max_lines);
        let first_row = self.row_at_y(metrics, metrics.text_rect.top());
        let headers_at = |row: usize| {
            rustext_core::structure::enclosing_headers(
                text,
                indentation,
                self.nearest_line(row),
                max_lines,
                MAX_SCANNED_LINES,
            )
        };
        let headers = headers_at(first_row);
        let headers = headers_at(first_row + headers.len());
        headers
            .into_iter()
            .enumerate()
            .take_while(|&(slot, line)| self.row_of_line(line) < first_row + slot + 1)
            .map(|(_, line)| line)
            .collect()
    }

    /// The width rows wrap at, in columns (0: no wrapping).
    pub(super) fn wrap_width_columns(&self, metrics: &Metrics) -> usize {
        if self.display_layout.is_some() && !self.under_given_layout.wraps {
            return 0;
        }
        let viewport_columns =
            ((metrics.text_rect.width() / metrics.char_width).floor() as usize).saturating_sub(1).max(10);
        match self.config.word_wrap {
            WordWrap::Off => 0,
            WordWrap::Viewport => viewport_columns,
            WordWrap::Column(columns) => columns.max(1),
            WordWrap::Bounded(columns) => columns.max(1).min(viewport_columns),
        }
    }

    /// The text line a row stands for, or the nearest one for padding and foreign rows.
    pub(super) fn nearest_line(&self, row: usize) -> usize {
        match self.layout() {
            Some(display_layout) => display_layout.nearest_line(row),
            None => row.min(self.state.text().last_line()),
        }
    }

    pub(super) fn row_top(&self, metrics: &Metrics, row: usize) -> f32 {
        metrics.text_rect.top() + self.config.padding_top + row as f32 * metrics.row_height - self.view.scroll_offset.y
    }

    pub(super) fn row_at_y(&self, metrics: &Metrics, y: f32) -> usize {
        let row = ((y - metrics.text_rect.top() - self.config.padding_top + self.view.scroll_offset.y)
            / metrics.row_height)
            .floor();
        (row.max(0.0) as usize).min(self.row_count().saturating_sub(1))
    }

    /// The lines the visible rows show (`None` when they show none of the editor's lines).
    pub(super) fn visible_lines(&self, metrics: &Metrics) -> Option<std::ops::RangeInclusive<usize>> {
        let mut lines = self.visible_rows(metrics).filter_map(|row| self.row_segment(row).map(|(line, _, _)| line));
        let first = lines.next()?;
        Some(first..=lines.next_back().unwrap_or(first))
    }

    pub(super) fn visible_rows(&self, metrics: &Metrics) -> std::ops::Range<usize> {
        let first = self.row_at_y(metrics, metrics.text_rect.top());
        let last = self.row_at_y(metrics, metrics.text_rect.bottom());
        first..last + 1
    }

    pub(super) fn text_left(&self, metrics: &Metrics) -> f32 {
        metrics.text_rect.left() - self.view.scroll_offset.x
    }
}
