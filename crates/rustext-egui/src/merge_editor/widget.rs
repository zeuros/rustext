//! The `MergeEditor` widget: the two inputs side by side with aligned rows, a check box per
//! conflict line, the editable result below and the toolbar.

use egui::{CursorIcon, Painter, Rect, Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use rustext_core::decoration::{Decoration, DecorationKind};
use rustext_core::display::{DisplayLayout, DisplayRow, RowContent};
use rustext_core::style::{LineStyler, Rgba};
use rustext_diff::merge::{MergeSide, RegionKind, Resolution};

use super::MergeDocument;
use crate::code_editor::{CodeEditor, EditorGeometry, EditorResponse, MouseTarget, ViewConfig, to_rgba};
use crate::keymap::Keymap;
use crate::theme::EditorTheme;

/// Aligned rows of the two inputs: each region takes as many rows as its longer side; picked
/// lines of a conflict show as resolved.
fn input_layouts(document: &MergeDocument, theme: &EditorTheme) -> (DisplayLayout, DisplayLayout) {
    let change = to_rgba(theme.merge_change_background);
    let conflict = to_rgba(theme.merge_conflict_background);
    let resolved = to_rgba(theme.merge_resolved_background);
    let mut ours_rows = Vec::new();
    let mut theirs_rows = Vec::new();
    for (region_index, region) in document.regions.iter().enumerate() {
        let picks = (region.kind == RegionKind::Conflict).then(|| document.line_picks(region_index)).flatten();
        let is_picked = |side: MergeSide, offset: usize| {
            picks.as_ref().is_some_and(|picks| picks.side(side).get(offset).copied().unwrap_or(false))
        };
        let height = region.ours.len().max(region.theirs.len());
        let (ours_background, theirs_background, marker) = match region.kind {
            RegionKind::Unchanged => (None, None, None),
            RegionKind::Ours => (Some(change), None, Some('+')),
            RegionKind::Theirs => (None, Some(change), Some('+')),
            RegionKind::Both => (Some(change), Some(change), Some('=')),
            RegionKind::Conflict => (Some(conflict), Some(conflict), Some('!')),
        };
        let side_row = |line: Option<usize>, background: Option<Rgba>| match line {
            None => DisplayRow::new(RowContent::Padding),
            Some(line) => {
                let row = DisplayRow::new(RowContent::Line(line));
                match (background, marker) {
                    (Some(background), Some(marker)) => row.with_background(background).with_marker(marker),
                    _ => row,
                }
            }
        };
        let line_background = |side: MergeSide, offset: usize, background: Option<Rgba>| {
            if is_picked(side, offset) { Some(resolved) } else { background }
        };
        for offset in 0..height {
            ours_rows.push(side_row(
                (offset < region.ours.len()).then_some(region.ours.start + offset),
                line_background(MergeSide::Ours, offset, ours_background),
            ));
            theirs_rows.push(side_row(
                (offset < region.theirs.len()).then_some(region.theirs.start + offset),
                line_background(MergeSide::Theirs, offset, theirs_background),
            ));
        }
    }
    for (rows, text) in [(&mut ours_rows, document.ours.text()), (&mut theirs_rows, document.theirs.text())] {
        if text.line_len(text.last_line()) == 0 {
            rows.push(DisplayRow::new(RowContent::Line(text.last_line())));
        }
    }
    let ours_layout = DisplayLayout::new(ours_rows, document.ours.text().line_count());
    let theirs_layout = DisplayLayout::new(theirs_rows, document.theirs.text().line_count());
    (ours_layout, theirs_layout)
}

/// Backgrounds of the regions in the result: changes taken, conflicts open or resolved.
fn result_decorations(document: &MergeDocument, theme: &EditorTheme) -> Vec<Decoration> {
    let text = document.result.text();
    document
        .regions
        .iter()
        .zip(&document.result_ranges)
        .zip(&document.choices)
        .filter_map(|((region, &(start, end)), choice)| {
            let color = match (region.kind, choice) {
                (RegionKind::Unchanged, _) => return None,
                (RegionKind::Conflict, None) => theme.merge_conflict_background,
                (RegionKind::Conflict, Some(_)) => theme.merge_resolved_background,
                _ => theme.merge_change_background,
            };
            let last_offset = end.max(start + 1) - 1;
            let (first_line, last_line) = (text.line_of_offset(start), text.line_of_offset(last_offset.max(start)));
            Some(Decoration::lines(text, first_line, last_line, DecorationKind::WholeLineBackground(to_rgba(color))))
        })
        .collect()
}

/// What the merge editor did this frame.
pub struct MergeResponse {
    pub result_changed: bool,
}

pub struct MergeEditor<'a> {
    document: &'a mut MergeDocument,
    view_config: &'a ViewConfig,
    theme: &'a EditorTheme,
    keymap: &'a Keymap,
    stylers: Option<[&'a mut dyn LineStyler; 3]>,
    labels: (&'a str, &'a str),
}

impl<'a> MergeEditor<'a> {
    pub fn new(
        document: &'a mut MergeDocument,
        view_config: &'a ViewConfig,
        theme: &'a EditorTheme,
        keymap: &'a Keymap,
    ) -> Self {
        Self { document, view_config, theme, keymap, stylers: None, labels: ("Ours", "Theirs") }
    }

    /// Highlighters for ours, theirs and the result.
    pub fn stylers(mut self, stylers: [&'a mut dyn LineStyler; 3]) -> Self {
        self.stylers = Some(stylers);
        self
    }

    /// Titles of the two inputs (`HEAD`, a branch name…).
    pub fn labels(mut self, ours: &'a str, theirs: &'a str) -> Self {
        self.labels = (ours, theirs);
        self
    }

    #[expect(clippy::too_many_lines, reason = "predates the complexity lints (D28)")]
    pub fn show(self, ui: &mut Ui) -> MergeResponse {
        let Self { document, view_config, theme, keymap, stylers, labels } = self;
        let [mut ours_styler, mut theirs_styler, mut result_styler] = match stylers {
            Some([ours, theirs, result]) => [Some(ours), Some(theirs), Some(result)],
            None => [None, None, None],
        };

        show_toolbar(ui, document);
        let rect = ui.available_rect_before_wrap();
        let header_height = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
        let inputs_bottom = rect.top() + rect.height() * 0.5;
        let split_x = rect.center().x;
        let ours_rect =
            Rect::from_min_max(pos2(rect.left(), rect.top() + header_height), pos2(split_x - 1.0, inputs_bottom));
        let theirs_rect =
            Rect::from_min_max(pos2(split_x + 1.0, rect.top() + header_height), pos2(rect.right(), inputs_bottom));
        let result_rect = Rect::from_min_max(pos2(rect.left(), inputs_bottom + header_height), rect.right_bottom());

        let painter = ui.painter();
        let header_font = egui::TextStyle::Body.resolve(ui.style());
        let header_color = theme.foreground;
        painter.text(
            pos2(rect.left() + 6.0, rect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            labels.0,
            header_font.clone(),
            header_color,
        );
        painter.text(
            pos2(split_x + 6.0, rect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            labels.1,
            header_font.clone(),
            header_color,
        );
        painter.text(
            pos2(rect.left() + 6.0, inputs_bottom + 3.0),
            egui::Align2::LEFT_TOP,
            "Result",
            header_font,
            header_color,
        );
        painter.vline(split_x, ours_rect.top()..=inputs_bottom, Stroke::new(2.0, theme.widget_border));
        painter.hline(rect.x_range(), inputs_bottom + 1.0, Stroke::new(2.0, theme.widget_border));

        let (ours_layout, theirs_layout) = input_layouts(document, theme);
        let shared_scroll = document.ours_view.scroll_offset;
        document.theirs_view.scroll_offset = shared_scroll;

        let ours_response = ui
            .scope_builder(UiBuilder::new().max_rect(ours_rect), |ui| {
                let mut editor =
                    CodeEditor::new(&mut document.ours, &mut document.ours_view, view_config, theme, keymap)
                        .id_salt("rustext-merge-ours")
                        .aria_label("Ours")
                        .display_layout(&ours_layout)
                        .glyph_margin(true)
                        .markers(true);
                if let Some(styler) = ours_styler.take() {
                    editor = editor.styler(styler);
                }
                editor.show(ui)
            })
            .inner;
        let theirs_response = ui
            .scope_builder(UiBuilder::new().max_rect(theirs_rect), |ui| {
                let mut editor =
                    CodeEditor::new(&mut document.theirs, &mut document.theirs_view, view_config, theme, keymap)
                        .id_salt("rustext-merge-theirs")
                        .aria_label("Theirs")
                        .display_layout(&theirs_layout)
                        .glyph_margin(true)
                        .markers(true);
                if let Some(styler) = theirs_styler.take() {
                    editor = editor.styler(styler);
                }
                editor.show(ui)
            })
            .inner;
        if document.theirs_view.scroll_offset != shared_scroll {
            document.ours_view.scroll_offset = document.theirs_view.scroll_offset;
            ui.ctx().request_repaint();
        } else if document.ours_view.scroll_offset != shared_scroll {
            ui.ctx().request_repaint();
        }

        let decorations = result_decorations(document, theme);
        let result_response = ui
            .scope_builder(UiBuilder::new().max_rect(result_rect), |ui| {
                let mut editor =
                    CodeEditor::new(&mut document.result, &mut document.result_view, view_config, theme, keymap)
                        .id_salt("rustext-merge-result")
                        .aria_label("Result")
                        .decorations(&decorations);
                if let Some(styler) = result_styler.take() {
                    editor = editor.styler(styler);
                }
                editor.show(ui)
            })
            .inner;
        ui.advance_cursor_after_rect(rect);

        for changes in &result_response.outcome.applied_changes {
            document.map_result_ranges(changes);
        }
        if result_response.pressed.is_some() {
            let head = document.result.selections().primary().head;
            if let Some(region) = document
                .region_at_result_offset(head)
                .filter(|&index| document.regions[index].kind == RegionKind::Conflict)
            {
                document.current_conflict = Some(region);
            }
        }
        for (response, side, editor_rect) in
            [(&ours_response, MergeSide::Ours, ours_rect), (&theirs_response, MergeSide::Theirs, theirs_rect)]
        {
            follow_input_pointer(ui, document, response, side);
            let view = match side {
                MergeSide::Ours => &document.ours_view,
                MergeSide::Theirs => &document.theirs_view,
            };
            if let Some(geometry) = view.geometry() {
                let glyph_margin = Rect::from_min_max(
                    pos2(editor_rect.left(), geometry.text_rect.top()),
                    pos2(editor_rect.left() + geometry.row_height, geometry.text_rect.bottom()),
                );
                paint_check_boxes(&ui.painter().with_clip_rect(glyph_margin), document, side, geometry, theme);
            }
        }
        let row_height = document.result_view.geometry().map_or(0.0, |geometry| geometry.row_height);
        if row_height > 0.0 && document.sync_result_scroll(row_height) {
            ui.ctx().request_repaint();
        }
        MergeResponse { result_changed: result_response.outcome.text_changed() }
    }
}

/// The conflict holding a line of one side, and the line's index in it.
fn conflict_of_side_line(document: &MergeDocument, side: MergeSide, line: usize) -> Option<(usize, usize)> {
    document
        .region_of_side_line(side, line)
        .filter(|&(region_index, _)| document.regions[region_index].kind == RegionKind::Conflict)
}

/// A click on a conflict line's check box picks or unpicks the line; any other click in a
/// conflict makes it the current one.
fn follow_input_pointer(ui: &Ui, document: &mut MergeDocument, response: &EditorResponse, side: MergeSide) {
    if let Some(MouseTarget::GlyphMargin { line }) = response.hovered
        && conflict_of_side_line(document, side, line).is_some()
    {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    match response.pressed {
        None => {}
        Some(MouseTarget::GlyphMargin { line }) => {
            if let Some((region_index, line_index)) = conflict_of_side_line(document, side, line) {
                let is_picked = document
                    .line_picks(region_index)
                    .is_some_and(|picks| picks.side(side).get(line_index).copied().unwrap_or(false));
                document.pick_line(region_index, side, line_index, !is_picked);
                document.current_conflict = Some(region_index);
                ui.ctx().request_repaint();
            }
        }
        Some(_) => {
            let state = match side {
                MergeSide::Ours => &document.ours,
                MergeSide::Theirs => &document.theirs,
            };
            let line = state.text().line_of_offset(state.selections().primary().head);
            let region = document.regions.iter().position(|region| {
                let range = match side {
                    MergeSide::Ours => region.ours,
                    MergeSide::Theirs => region.theirs,
                };
                region.kind == RegionKind::Conflict && (range.contains(line) || range.is_empty() && range.start == line)
            });
            if region.is_some() {
                document.current_conflict = region;
            }
        }
    }
}

/// A check box in the glyph margin (the painter's clip rect) of each conflict line of one side,
/// ticked when the line is picked.
fn paint_check_boxes(
    painter: &Painter,
    document: &MergeDocument,
    side: MergeSide,
    geometry: EditorGeometry,
    theme: &EditorTheme,
) {
    let row_height = geometry.row_height;
    let margin = painter.clip_rect();
    let box_size = (row_height * 0.6).round();

    let first_rows = document.region_first_rows();
    for (region_index, region) in document.regions.iter().enumerate() {
        if region.kind != RegionKind::Conflict {
            continue;
        }
        let picks = document.line_picks(region_index);
        let line_count = match side {
            MergeSide::Ours => region.ours.len(),
            MergeSide::Theirs => region.theirs.len(),
        };
        for line_index in 0..line_count {
            let top = geometry.row_top(first_rows[region_index] + line_index);
            if top > margin.bottom() || top + row_height < margin.top() {
                continue;
            }
            let check_box =
                Rect::from_center_size(pos2(margin.center().x, top + row_height / 2.0), vec2(box_size, box_size));
            let is_picked = picks.as_ref().is_some_and(|picks| picks.side(side)[line_index]);
            if is_picked {
                painter.rect_filled(check_box, 2.0, theme.link);
                let tick = [vec2(0.22, 0.52), vec2(0.42, 0.72), vec2(0.78, 0.3)]
                    .map(|fraction| check_box.lerp_inside(fraction))
                    .to_vec();
                painter.add(Shape::line(tick, Stroke::new(1.5, theme.background)));
            } else {
                painter.rect_stroke(check_box, 2.0, Stroke::new(1.0, theme.line_number), StrokeKind::Inside);
            }
        }
    }
}

fn show_toolbar(ui: &mut Ui, document: &mut MergeDocument) {
    ui.horizontal(|ui| {
        let conflicts = document.conflict_indexes();
        let unresolved = document.unresolved_conflict_count();
        let position =
            document.current_conflict.and_then(|current| conflicts.iter().position(|&index| index == current));
        match position {
            Some(position) => {
                ui.label(format!("Conflict {} of {} ({unresolved} unresolved)", position + 1, conflicts.len()))
            }
            None if conflicts.is_empty() => ui.label("No conflicts"),
            None => ui.label(format!("{} conflicts ({unresolved} unresolved)", conflicts.len())),
        };
        if ui.button("Previous").clicked() {
            document.go_to_conflict(false);
        }
        if ui.button("Next").clicked() {
            document.go_to_conflict(true);
        }
        ui.separator();
        if let Some(current) = document.current_conflict {
            let choices = [
                ("Accept ours", Resolution::Ours),
                ("Accept theirs", Resolution::Theirs),
                ("Ours then theirs", Resolution::OursThenTheirs),
                ("Theirs then ours", Resolution::TheirsThenOurs),
                ("Base", Resolution::Base),
            ];
            for (label, resolution) in choices {
                let is_chosen = document.resolution(current) == Some(resolution);
                if ui.selectable_label(is_chosen, label).clicked() {
                    document.accept(current, resolution);
                }
            }
        }
        ui.separator();
        if ui.button("All ours").clicked() {
            document.accept_all(Resolution::Ours);
        }
        if ui.button("All theirs").clicked() {
            document.accept_all(Resolution::Theirs);
        }
    });
}
