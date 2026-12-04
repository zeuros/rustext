//! A diff as editor rows and decorations: what each side of a side-by-side view, or the single
//! editor of an inline view, paints. Pure functions; the widget passes the results to its
//! code editors.

use rustext_core::decoration::{Decoration, DecorationKind};
use rustext_core::display::{DisplayLayout, DisplayRow, RowContent};
use rustext_core::services::CodeLens;
use rustext_core::structure::FoldRange;
use rustext_core::style::Rgba;
use rustext_core::{Position, Text};

use crate::layout::{CollapseOptions, RowKind, Segment, collapse_unchanged, inline_rows, side_by_side_rows};
use crate::line_diff::{LineDiff, LineRange};

/// Colors of a diff, as data (the widget's theme provides them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DiffColors {
    pub removed_line: Rgba,
    pub added_line: Rgba,
    pub removed_text: Rgba,
    pub added_text: Rgba,
    /// Lines of a moved block, on both sides.
    pub moved_line: Rgba,
}

/// How unchanged regions are shown: all of them, or collapsed except the ones the user opened
/// (identified by the old line they start at, stable while the new side is edited); the
/// blocks folded on each side (D31); and whether each hunk has a header row for its actions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collapsing {
    pub options: Option<CollapseOptions>,
    pub expanded_old_lines: Vec<usize>,
    pub old_folds: Vec<FoldRange>,
    pub new_folds: Vec<FoldRange>,
    /// A code lens row above each hunk, on the new side, for lenses on `hunk.new.start` (the
    /// host's hunk actions, D44). The old side gets padding beside it.
    pub hunk_headers: bool,
}

/// Where each side's lines wrap (`points[line]`: the start columns of its continuation rows,
/// as the editor showing it wraps them); empty when a side doesn't wrap.
#[derive(Clone, Copy, Debug, Default)]
pub struct WrapPoints<'a> {
    pub old: &'a [Vec<usize>],
    pub new: &'a [Vec<usize>],
}

impl<'a> WrapPoints<'a> {
    pub const NONE: WrapPoints<'static> = WrapPoints { old: &[], new: &[] };

    fn of(points: &'a [Vec<usize>], line: Option<usize>) -> &'a [usize] {
        line.and_then(|line| points.get(line)).map_or(&[], Vec::as_slice)
    }
}

/// The rows of a line on one side: its row, a row per continuation (same background), then
/// padding up to `height` rows (the other side's line wraps more).
fn push_line_rows(rows: &mut Vec<DisplayRow>, first: DisplayRow, line: Option<usize>, points: &[usize], height: usize) {
    let background = first.background;
    rows.push(first);
    if let Some(line) = line {
        rows.extend(points.iter().map(|&start_column| {
            let row = DisplayRow::new(RowContent::Wrapped { line, start_column });
            match background {
                Some(background) => row.with_background(background),
                None => row,
            }
        }));
    }
    let shown = 1 + if line.is_some() { points.len() } else { 0 };
    rows.extend((shown..height).map(|_| DisplayRow::new(RowContent::Padding)));
}

/// One row of either layout, before it becomes a `DisplayRow` for one side.
struct DiffRow {
    old_line: Option<usize>,
    new_line: Option<usize>,
    kind: RowKind,
    hunk_index: Option<usize>,
}

/// The header row above `row` when it is the first row of a hunk: a code lens row for the
/// hunk's first new line (the line after it, for a deletion).
fn hunk_header_row(diff: &LineDiff, rows: &[DiffRow], row: usize, hunk_headers: bool) -> Option<DisplayRow> {
    let hunk_index = rows[row].hunk_index.filter(|_| hunk_headers)?;
    let is_first_row = row == 0 || rows[row - 1].hunk_index != Some(hunk_index);
    is_first_row.then(|| DisplayRow::new(RowContent::CodeLens(diff.hunks[hunk_index].new.start)))
}

/// Which rows the folds hide: on the side of a fold, the rows after its header's up to the
/// row of the first line after it; the rows between with no line of that side (the other
/// side's changes) are hidden with them, so both sides stay aligned (D31).
fn rows_hidden_by_folds(rows: &[DiffRow], folds_of_sides: [(&[FoldRange], bool); 2]) -> Vec<bool> {
    let mut is_hidden = vec![false; rows.len()];
    for (folds, is_old_side) in folds_of_sides {
        let line_of = |row: &DiffRow| if is_old_side { row.old_line } else { row.new_line };
        for fold in folds {
            let Some(header_row) = rows.iter().position(|row| line_of(row) == Some(fold.header_line)) else {
                continue;
            };
            let first_hidden_row = header_row + 1;
            let end_row = rows[first_hidden_row..]
                .iter()
                .position(|row| line_of(row).is_some_and(|line| line > fold.last_hidden_line))
                .map_or(rows.len(), |offset| first_hidden_row + offset);
            is_hidden[first_hidden_row..end_row].fill(true);
        }
    }
    is_hidden
}

/// The lines of one side that moved, and those starting a moved block (which get a code lens
/// row naming where the block went, D30).
struct MovedLines {
    blocks: Vec<LineRange>,
}

impl MovedLines {
    fn of(diff: &LineDiff, is_old_side: bool) -> Self {
        let blocks = diff.moves.iter().map(|moved| if is_old_side { moved.old } else { moved.new }).collect();
        Self { blocks }
    }

    fn contains(&self, line: Option<usize>) -> bool {
        line.is_some_and(|line| self.blocks.iter().any(|block| block.contains(line)))
    }

    /// The lens row above `line` when a moved block starts there.
    fn lens_row(&self, line: Option<usize>) -> Option<DisplayRow> {
        let line = line.filter(|&line| self.blocks.iter().any(|block| block.start == line))?;
        Some(DisplayRow::new(RowContent::CodeLens(line)))
    }
}

/// The code lenses of the moved blocks, for the old and the new side: "Moved to line 12" above
/// the old block, "Moved from line 3" above the new one. The lenses of each side are in the
/// order of `diff.moves`, so a clicked lens's index is its move's.
pub fn move_code_lenses(diff: &LineDiff) -> (Vec<CodeLens>, Vec<CodeLens>) {
    let old =
        diff.moves.iter().map(|moved| CodeLens::new(moved.old.start, format!("Moved to line {}", moved.new.start + 1)));
    let new = diff
        .moves
        .iter()
        .map(|moved| CodeLens::new(moved.new.start, format!("Moved from line {}", moved.old.start + 1)));
    (old.collect(), new.collect())
}

/// Rows grouped into shown and collapsed segments, with each collapsed segment's lines on both
/// sides.
fn segments_of(rows: &[DiffRow], collapsing: &Collapsing) -> Vec<Segment> {
    let Some(options) = collapsing.options else {
        return vec![Segment::Shown { start_row: 0, end_row: rows.len() }];
    };
    let kinds: Vec<RowKind> = rows.iter().map(|row| row.kind).collect();
    let expanded_start_rows: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            row.kind == RowKind::Unchanged
                && row.old_line.is_some_and(|line| collapsing.expanded_old_lines.contains(&line))
        })
        .map(|(row, _)| row)
        .collect();
    let segments = collapse_unchanged(&kinds, &options, &[]);
    // A segment is expanded when the user opened the region starting at one of its rows.
    segments
        .into_iter()
        .map(|segment| match segment {
            Segment::Collapsed { start_row, end_row }
                if expanded_start_rows.iter().any(|row| (start_row..end_row).contains(row)) =>
            {
                Segment::Shown { start_row, end_row }
            }
            other => other,
        })
        .collect()
}

/// The display row of a diff row on one side, `None` for a side with no line.
fn side_row(
    line: Option<usize>,
    kind: RowKind,
    is_old_side: bool,
    moved: &MovedLines,
    colors: &DiffColors,
) -> DisplayRow {
    let is_moved = moved.contains(line);
    let Some(line) = line else { return DisplayRow::new(RowContent::Padding) };
    let row = DisplayRow::new(RowContent::Line(line));
    match (kind, is_old_side) {
        (RowKind::Unchanged, _) => row,
        (_, true) => {
            row.with_background(if is_moved { colors.moved_line } else { colors.removed_line }).with_marker('-')
        }
        (_, false) => {
            row.with_background(if is_moved { colors.moved_line } else { colors.added_line }).with_marker('+')
        }
    }
}

fn collapsed_row(rows: &[DiffRow], segment_rows: std::ops::Range<usize>, is_old_side: bool) -> DisplayRow {
    let line_of = |row: &DiffRow| if is_old_side { row.old_line } else { row.new_line };
    let first_line = rows[segment_rows.clone()].iter().find_map(line_of).unwrap_or(0);
    let last_line = rows[segment_rows].iter().rev().find_map(line_of).unwrap_or(first_line);
    DisplayRow::new(RowContent::Collapsed { first_line, last_line })
}

/// Rows of the old and new editors of a side-by-side view, aligned row for row: a line that
/// wraps into more rows than the line beside it gets padding beside its continuations.
#[expect(clippy::too_many_arguments, reason = "predates the complexity lints (D28)")]
pub fn side_by_side_layouts(
    diff: &LineDiff,
    old: &Text,
    new: &Text,
    collapsing: &Collapsing,
    colors: &DiffColors,
    wraps: &WrapPoints<'_>,
) -> (DisplayLayout, DisplayLayout) {
    let rows: Vec<DiffRow> = side_by_side_rows(diff)
        .into_iter()
        .map(|row| DiffRow {
            old_line: row.old_line,
            new_line: row.new_line,
            kind: row.kind,
            hunk_index: row.hunk_index,
        })
        .collect();
    let (old_moved, new_moved) = (MovedLines::of(diff, true), MovedLines::of(diff, false));
    let is_folded = rows_hidden_by_folds(
        &rows,
        [(collapsing.old_folds.as_slice(), true), (collapsing.new_folds.as_slice(), false)],
    );
    let mut old_rows = Vec::with_capacity(rows.len());
    let mut new_rows = Vec::with_capacity(rows.len());
    for segment in segments_of(&rows, collapsing) {
        match segment {
            Segment::Shown { start_row, end_row } => {
                for (index, row) in (start_row..end_row).filter(|&row| !is_folded[row]).map(|row| (row, &rows[row])) {
                    // A header and a moved block starting on its first line share the row.
                    let header = hunk_header_row(diff, &rows, index, collapsing.hunk_headers);
                    let (old_lens, new_lens) =
                        (old_moved.lens_row(row.old_line), header.or_else(|| new_moved.lens_row(row.new_line)));
                    if old_lens.is_some() || new_lens.is_some() {
                        old_rows.push(old_lens.unwrap_or(DisplayRow::new(RowContent::Padding)));
                        new_rows.push(new_lens.unwrap_or(DisplayRow::new(RowContent::Padding)));
                    }
                    let old_points = WrapPoints::of(wraps.old, row.old_line);
                    let new_points = WrapPoints::of(wraps.new, row.new_line);
                    let height = 1 + old_points.len().max(new_points.len());
                    let old_first = side_row(row.old_line, row.kind, true, &old_moved, colors);
                    push_line_rows(&mut old_rows, old_first, row.old_line, old_points, height);
                    let new_first = side_row(row.new_line, row.kind, false, &new_moved, colors);
                    push_line_rows(&mut new_rows, new_first, row.new_line, new_points, height);
                }
            }
            Segment::Collapsed { start_row, end_row } => {
                old_rows.push(collapsed_row(&rows, start_row..end_row, true));
                new_rows.push(collapsed_row(&rows, start_row..end_row, false));
            }
        }
    }
    push_trailing_empty_line(&mut old_rows, old, diff.old_line_count);
    push_trailing_empty_line(&mut new_rows, new, diff.new_line_count);
    (DisplayLayout::new(old_rows, old.line_count()), DisplayLayout::new(new_rows, new.line_count()))
}

/// The row of a removed line in an inline view: a line of the old text, foreign to the editor.
fn removed_foreign_row(old_line: usize, old_moved: &MovedLines, colors: &DiffColors) -> DisplayRow {
    let background = if old_moved.contains(Some(old_line)) { colors.moved_line } else { colors.removed_line };
    DisplayRow::new(RowContent::Foreign(old_line)).with_background(background).with_marker('-')
}

/// Rows of the new editor of an inline view: removed lines are foreign rows from the old text
/// (they don't wrap), the new text's lines wrap at `new_wrap_points`.
pub fn inline_layout(
    diff: &LineDiff,
    new: &Text,
    collapsing: &Collapsing,
    colors: &DiffColors,
    new_wrap_points: &[Vec<usize>],
) -> DisplayLayout {
    let rows: Vec<DiffRow> = inline_rows(diff)
        .into_iter()
        .map(|row| DiffRow {
            old_line: row.old_line,
            new_line: row.new_line,
            kind: row.kind,
            hunk_index: row.hunk_index,
        })
        .collect();
    let (old_moved, new_moved) = (MovedLines::of(diff, true), MovedLines::of(diff, false));
    let is_folded = rows_hidden_by_folds(&rows, [(&[], true), (collapsing.new_folds.as_slice(), false)]);
    let mut display_rows = Vec::with_capacity(rows.len());
    for segment in segments_of(&rows, collapsing) {
        match segment {
            Segment::Shown { start_row, end_row } => {
                let mut header_line = None;
                for (index, row) in (start_row..end_row).filter(|&row| !is_folded[row]).map(|row| (row, &rows[row])) {
                    if let Some(header) = hunk_header_row(diff, &rows, index, collapsing.hunk_headers) {
                        header_line = rows[index].hunk_index.map(|hunk| diff.hunks[hunk].new.start);
                        display_rows.push(header);
                    }
                    match (row.kind, row.old_line, row.new_line) {
                        (RowKind::Removed, Some(old_line), _) => {
                            display_rows.push(removed_foreign_row(old_line, &old_moved, colors));
                        }
                        (_, _, new_line) => {
                            // A moved block starting on the hunk's first line shares its header.
                            display_rows.extend(new_moved.lens_row(new_line).filter(|_| new_line != header_line));
                            let points = WrapPoints::of(new_wrap_points, new_line);
                            let first = side_row(new_line, row.kind, false, &new_moved, colors);
                            push_line_rows(&mut display_rows, first, new_line, points, 1 + points.len());
                        }
                    }
                }
            }
            Segment::Collapsed { start_row, end_row } => {
                display_rows.push(collapsed_row(&rows, start_row..end_row, false))
            }
        }
    }
    push_trailing_empty_line(&mut display_rows, new, diff.new_line_count);
    DisplayLayout::new(display_rows, new.line_count())
}

/// A text ending with a newline has an empty last line that git doesn't count: give it a row
/// so the cursor can go there.
fn push_trailing_empty_line(rows: &mut Vec<DisplayRow>, text: &Text, git_line_count: usize) {
    if text.line_count() > git_line_count {
        rows.push(DisplayRow::new(RowContent::Line(text.last_line())));
    }
}

/// What a line of a change is, for a screen reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReadLineKind {
    Unchanged,
    Removed,
    Added,
}

/// A line of a change as the accessible diff viewer reads it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReadLine {
    pub kind: ReadLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

impl ReadLine {
    /// The words a screen reader says: `removed line 9: …`, `added line 10: …`, `line 8: …`
    /// (1-based line numbers, of the side the line is on).
    pub fn spoken(&self) -> String {
        match (self.kind, self.old_line, self.new_line) {
            (ReadLineKind::Removed, Some(line), _) => format!("removed line {}: {}", line + 1, self.text),
            (ReadLineKind::Added, _, Some(line)) => format!("added line {}: {}", line + 1, self.text),
            (_, _, line) => format!("line {}: {}", line.or(self.old_line).unwrap_or(0) + 1, self.text),
        }
    }
}

/// The lines of hunk `index`: up to `context` unchanged lines before, the removed lines, the
/// added lines, up to `context` unchanged lines after.
pub fn hunk_read_lines(diff: &LineDiff, old: &Text, new: &Text, index: usize, context: usize) -> Vec<ReadLine> {
    let Some(hunk) = diff.hunks.get(index) else { return Vec::new() };
    let unchanged = |old_line: usize, new_line: usize| ReadLine {
        kind: ReadLineKind::Unchanged,
        old_line: Some(old_line),
        new_line: Some(new_line),
        text: new.line_content(new_line),
    };
    let before = context.min(hunk.old.start).min(hunk.new.start);
    let after = context.min(diff.old_line_count - hunk.old.end).min(diff.new_line_count - hunk.new.end);
    let mut lines: Vec<ReadLine> =
        (1..=before).rev().map(|distance| unchanged(hunk.old.start - distance, hunk.new.start - distance)).collect();
    lines.extend((hunk.old.start..hunk.old.end).map(|line| ReadLine {
        kind: ReadLineKind::Removed,
        old_line: Some(line),
        new_line: None,
        text: old.line_content(line),
    }));
    lines.extend((hunk.new.start..hunk.new.end).map(|line| ReadLine {
        kind: ReadLineKind::Added,
        old_line: None,
        new_line: Some(line),
        text: new.line_content(line),
    }));
    lines.extend((0..after).map(|distance| unchanged(hunk.old.end + distance, hunk.new.end + distance)));
    lines
}

/// Backgrounds of the changed words: on the old text, and on the new text.
pub fn inner_change_decorations(
    diff: &LineDiff,
    old: &Text,
    new: &Text,
    colors: &DiffColors,
) -> (Vec<Decoration>, Vec<Decoration>) {
    let decoration = |text: &Text, start: Position, end: Position, color: Rgba| {
        let end = Position::new(end.line, end.column.min(text.line_len(end.line)));
        Decoration::new(text.offset(start), text.offset(end), DecorationKind::Background(color))
    };
    let changes = diff.hunks.iter().flat_map(|hunk| hunk.inner_changes.iter());
    let old_decorations = changes
        .clone()
        .filter(|change| !change.old.is_empty())
        .map(|change| decoration(old, change.old.start, change.old.end, colors.removed_text))
        .collect();
    let new_decorations = changes
        .filter(|change| !change.new.is_empty())
        .map(|change| decoration(new, change.new.start, change.new.end, colors.added_text))
        .collect();
    (old_decorations, new_decorations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line_diff::{DiffOptions, diff_lines};

    const COLORS: DiffColors = DiffColors {
        removed_line: Rgba::rgb(255, 0, 0),
        added_line: Rgba::rgb(0, 255, 0),
        removed_text: Rgba::rgb(128, 0, 0),
        added_text: Rgba::rgb(0, 128, 0),
        moved_line: Rgba::rgb(0, 0, 255),
    };

    fn contents(layout: &DisplayLayout) -> Vec<RowContent> {
        layout.rows().iter().map(|row| row.content).collect()
    }

    #[test]
    fn a_fold_on_the_new_side_hides_the_rows_beside_it_too() {
        let old = Text::new("fn f() {\n    a;\n    b;\n}\nend\n");
        let new = Text::new("fn f() {\n    a;\n    c;\n}\nend\n");
        let diff = diff_lines(&old, &new, &DiffOptions::default());
        let new_folds = vec![FoldRange { header_line: 0, last_hidden_line: 2 }];
        let collapsing = Collapsing { new_folds, ..Collapsing::default() };

        let (old_layout, new_layout) = side_by_side_layouts(&diff, &old, &new, &collapsing, &COLORS, &WrapPoints::NONE);

        // The removed `b;` row sits between `a;` and `c;`: it goes with the fold.
        let shown = |layout: &DisplayLayout| -> Vec<RowContent> { contents(layout)[..3].to_vec() };
        assert_eq!(shown(&new_layout), vec![RowContent::Line(0), RowContent::Line(3), RowContent::Line(4)]);
        assert_eq!(shown(&old_layout), vec![RowContent::Line(0), RowContent::Line(3), RowContent::Line(4)]);
    }

    #[test]
    fn a_fold_on_the_old_side_hides_its_lines_inline_not() {
        let old = Text::new("fn f() {\n    a;\n}\n");
        let new = Text::new("fn f() {\n    a;\n}\nnew\n");
        let diff = diff_lines(&old, &new, &DiffOptions::default());
        let old_folds = vec![FoldRange { header_line: 0, last_hidden_line: 1 }];
        let collapsing = Collapsing { old_folds, ..Collapsing::default() };

        let (old_layout, _) = side_by_side_layouts(&diff, &old, &new, &collapsing, &COLORS, &WrapPoints::NONE);
        let inline = inline_layout(&diff, &new, &collapsing, &COLORS, &[]);

        assert_eq!(contents(&old_layout)[..2], [RowContent::Line(0), RowContent::Line(2)]);
        assert_eq!(contents(&inline)[..2], [RowContent::Line(0), RowContent::Line(1)]);
    }

    fn with_headers() -> Collapsing {
        Collapsing { hunk_headers: true, ..Collapsing::default() }
    }

    #[test]
    fn a_hunk_header_row_is_above_each_hunk_on_the_new_side() {
        let (old, new) = (Text::new("a\nb\nc\nd\n"), Text::new("a\nB\nc\nD\nE\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let (old_layout, new_layout) =
            side_by_side_layouts(&diff, &old, &new, &with_headers(), &COLORS, &WrapPoints::NONE);

        use RowContent::{CodeLens, Line, Padding};
        let new_rows = [Line(0), CodeLens(1), Line(1), Line(2), CodeLens(3), Line(3), Line(4), Line(5)];
        assert_eq!(contents(&new_layout), new_rows);
        let old_rows = [Line(0), Padding, Line(1), Line(2), Padding, Line(3), Padding, Line(4)];
        assert_eq!(contents(&old_layout), old_rows);
    }

    #[test]
    fn a_deletion_header_is_a_lens_row_for_the_line_after_it() {
        let (old, new) = (Text::new("a\nb\nc\n"), Text::new("a\nc\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let (_, new_layout) = side_by_side_layouts(&diff, &old, &new, &with_headers(), &COLORS, &WrapPoints::NONE);
        let inline = inline_layout(&diff, &new, &with_headers(), &COLORS, &[]);

        use RowContent::{CodeLens, Foreign, Line, Padding};
        assert_eq!(contents(&new_layout)[..4], [Line(0), CodeLens(1), Padding, Line(1)]);
        assert_eq!(contents(&inline)[..4], [Line(0), CodeLens(1), Foreign(1), Line(1)]);
    }

    #[test]
    fn a_moved_block_starting_a_hunk_shares_its_header_row() {
        let main = "fn main() {\n    println!(\"hello\");\n}\n";
        let helper = "fn helper() -> u32 {\n    let answer = 42;\n    answer\n}\n";
        let (old, new) = (Text::new(&format!("{main}{helper}")), Text::new(&format!("{helper}{main}")));
        let diff = diff_lines(&old, &new, &DiffOptions { detect_moves: true, ..DiffOptions::default() });
        let moved_start = diff.moves[0].new.start;
        assert!(diff.hunks.iter().any(|hunk| hunk.new.start == moved_start), "{diff:?}");

        let (_, new_layout) = side_by_side_layouts(&diff, &old, &new, &with_headers(), &COLORS, &WrapPoints::NONE);
        let inline = inline_layout(&diff, &new, &with_headers(), &COLORS, &[]);

        for layout in [&new_layout, &inline] {
            let lens_rows = contents(layout).iter().filter(|row| **row == RowContent::CodeLens(moved_start)).count();
            assert_eq!(lens_rows, 1);
        }
    }

    /// `main` moved below `helper`: old lines 0..3 are new lines 5..8.
    fn moved_function_diff() -> (Text, Text, LineDiff) {
        let main = "fn main() {\n    println!(\"hello\");\n}\n";
        let helper = "fn helper() -> u32 {\n    let answer = 42;\n    answer\n}\n";
        let (old, new) = (Text::new(&format!("{main}\n{helper}")), Text::new(&format!("{helper}\n{main}")));
        let diff = diff_lines(&old, &new, &DiffOptions { detect_moves: true, ..DiffOptions::default() });
        assert_eq!(diff.moves.len(), 1);
        (old, new, diff)
    }

    #[test]
    fn a_moved_block_has_a_lens_row_above_it_on_both_sides() {
        let (old, new, diff) = moved_function_diff();

        let (old_layout, new_layout) =
            side_by_side_layouts(&diff, &old, &new, &Collapsing::default(), &COLORS, &WrapPoints::NONE);

        let old_rows = contents(&old_layout);
        let new_rows = contents(&new_layout);
        assert_eq!(old_rows.len(), new_rows.len());
        let old_lens_row = old_rows.iter().position(|row| *row == RowContent::CodeLens(0)).expect("old lens");
        assert_eq!(old_rows[old_lens_row + 1], RowContent::Line(0));
        assert_eq!(new_rows[old_lens_row], RowContent::Padding);
        let new_lens_row = new_rows.iter().position(|row| *row == RowContent::CodeLens(5)).expect("new lens");
        assert_eq!(new_rows[new_lens_row + 1], RowContent::Line(5));
    }

    #[test]
    fn moved_lines_have_the_moved_color() {
        let (old, new, diff) = moved_function_diff();

        let (old_layout, new_layout) =
            side_by_side_layouts(&diff, &old, &new, &Collapsing::default(), &COLORS, &WrapPoints::NONE);

        let background_of = |layout: &DisplayLayout, line: usize| {
            layout.rows().iter().find(|row| row.content == RowContent::Line(line)).and_then(|row| row.background)
        };
        assert_eq!(background_of(&old_layout, 1), Some(COLORS.moved_line));
        assert_eq!(background_of(&new_layout, 6), Some(COLORS.moved_line));
        assert_eq!(background_of(&old_layout, 3), Some(COLORS.removed_line));
    }

    #[test]
    fn the_inline_view_names_where_a_block_came_from() {
        let (_, new, diff) = moved_function_diff();

        let layout = inline_layout(&diff, &new, &Collapsing::default(), &COLORS, &[]);

        let rows = contents(&layout);
        let lens_row = rows.iter().position(|row| *row == RowContent::CodeLens(5)).expect("lens");
        assert_eq!(rows[lens_row + 1], RowContent::Line(5));
        let (_, new_lenses) = move_code_lenses(&diff);
        assert_eq!(new_lenses[0].label, "Moved from line 1");
    }

    #[test]
    fn a_change_reads_as_removed_and_added_lines_with_context() {
        let (old, new) = (Text::new("a\nb\nc\nd\n"), Text::new("a\nB\nc\nd\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let spoken: Vec<String> = hunk_read_lines(&diff, &old, &new, 0, 1).iter().map(ReadLine::spoken).collect();

        assert_eq!(spoken, vec!["line 1: a", "removed line 2: b", "added line 2: B", "line 3: c"]);
    }

    #[test]
    fn a_wrapped_line_gets_padding_beside_its_continuations() {
        let (old, new) = (Text::new("long line\nsame"), Text::new("short\nsame"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());
        let old_points = vec![vec![5], vec![]];
        let wraps = WrapPoints { old: &old_points, new: &[] };

        let (old_layout, new_layout) = side_by_side_layouts(&diff, &old, &new, &Collapsing::default(), &COLORS, &wraps);

        assert_eq!(
            contents(&old_layout),
            vec![RowContent::Line(0), RowContent::Wrapped { line: 0, start_column: 5 }, RowContent::Line(1)]
        );
        assert_eq!(contents(&new_layout), vec![RowContent::Line(0), RowContent::Padding, RowContent::Line(1)]);
        assert_eq!(old_layout.rows()[1].background, Some(COLORS.removed_line));
    }

    #[test]
    fn side_by_side_sides_have_the_same_row_count() {
        let (old, new) = (Text::new("a\nb\nc\n"), Text::new("a\nB\nB2\nc\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let (old_layout, new_layout) =
            side_by_side_layouts(&diff, &old, &new, &Collapsing::default(), &COLORS, &WrapPoints::NONE);

        assert_eq!(
            contents(&old_layout),
            vec![
                RowContent::Line(0),
                RowContent::Line(1),
                RowContent::Padding,
                RowContent::Line(2),
                RowContent::Line(3)
            ]
        );
        assert_eq!(old_layout.row_count(), new_layout.row_count());
        assert_eq!(new_layout.rows()[2].marker, Some('+'));
    }

    #[test]
    fn inline_shows_removed_lines_as_foreign_rows() {
        let (old, new) = (Text::new("a\nb\n"), Text::new("a\nc\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let layout = inline_layout(&diff, &new, &Collapsing::default(), &COLORS, &[]);

        assert_eq!(
            contents(&layout),
            vec![RowContent::Line(0), RowContent::Foreign(1), RowContent::Line(1), RowContent::Line(2)]
        );
    }

    #[test]
    fn collapsed_regions_become_one_row_per_side_until_expanded() {
        let old_content: String = (0..20).map(|line| format!("line {line}\n")).collect();
        let new_content = old_content.replace("line 10\n", "changed\n");
        let (old, new) = (Text::new(&old_content), Text::new(&new_content));
        let diff = diff_lines(&old, &new, &DiffOptions::default());
        let options = Some(CollapseOptions { context_rows: 1, minimum_collapsed_rows: 3 });

        let (old_layout, _) = side_by_side_layouts(
            &diff,
            &old,
            &new,
            &Collapsing { options, ..Collapsing::default() },
            &COLORS,
            &WrapPoints::NONE,
        );
        assert_eq!(old_layout.rows()[0].content, RowContent::Collapsed { first_line: 0, last_line: 8 });
        assert_eq!(old_layout.row_count(), 1 + 3 + 1 + 1);

        let expanded = Collapsing { options, expanded_old_lines: vec![0], ..Collapsing::default() };
        let (old_layout, _) = side_by_side_layouts(&diff, &old, &new, &expanded, &COLORS, &WrapPoints::NONE);
        assert_eq!(old_layout.rows()[0].content, RowContent::Line(0));
    }

    #[test]
    fn inner_changes_become_backgrounds_on_both_texts() {
        let (old, new) = (Text::new("let a = 1;\n"), Text::new("let b = 1;\n"));
        let diff = diff_lines(&old, &new, &DiffOptions::default());

        let (old_decorations, new_decorations) = inner_change_decorations(&diff, &old, &new, &COLORS);

        assert_eq!((old_decorations[0].start, old_decorations[0].end), (4, 5));
        assert_eq!((new_decorations[0].start, new_decorations[0].end), (4, 5));
    }
}
