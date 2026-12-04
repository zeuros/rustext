//! Git's unified diff of one file (`git diff`, any `-U` context, `-w` included) to a `LineDiff`, so
//! a diff editor shows exactly Git's hunks (DECISIONS D41). Inner changes and moves are computed
//! on top, as `diff_lines` does. `git_hunk_picks` numbers picked lines the way the patch does.

use std::fmt;
use std::time::Instant;

use rustext_core::Text;

use crate::line_diff::{DiffOptions, LineDiff, LineRange, git_line_count, line_diff_of};
use crate::line_endings::line_ending_change;
use crate::patch::LineSelection;

/// Why a unified diff doesn't describe the two texts. Lines are counted from 0 in the patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnifiedDiffError {
    /// A `@@ -a,b +c,d @@` line that doesn't parse.
    BadHunkHeader { patch_line: usize },
    /// A line inside a hunk that is no context, removed or added line, or a line after a hunk
    /// that starts no new one (a second file, say).
    UnexpectedLine { patch_line: usize },
    /// The patch ends before a hunk has the lines its header counts.
    TruncatedHunk { patch_line: usize },
    /// A removed (or added) line that is not the old (or new) text's line there, or past its
    /// end: the texts changed since the diff was made.
    LineMismatch { patch_line: usize },
}

impl fmt::Display for UnifiedDiffError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, patch_line) = match self {
            Self::BadHunkHeader { patch_line } => ("bad hunk header", patch_line),
            Self::UnexpectedLine { patch_line } => ("unexpected line", patch_line),
            Self::TruncatedHunk { patch_line } => ("hunk shorter than its header", patch_line),
            Self::LineMismatch { patch_line } => ("line not in the texts", patch_line),
        };
        write!(formatter, "{what} at patch line {}", patch_line + 1)
    }
}

impl std::error::Error for UnifiedDiffError {}

/// One hunk header's start lines (0-based) and line counts.
struct HunkHeader {
    old_start: usize,
    old_count: usize,
    new_start: usize,
    new_count: usize,
}

/// `-a,b` or `-a` (a count of 1); a range of no lines names the line before it, so it starts at `a`.
fn parse_range(range: &str, sign: char) -> Option<(usize, usize)> {
    let range = range.strip_prefix(sign)?;
    let (start, count) = match range.split_once(',') {
        Some((start, count)) => (start.parse::<usize>().ok()?, count.parse::<usize>().ok()?),
        None => (range.parse::<usize>().ok()?, 1),
    };
    let start = if count == 0 { start } else { start.checked_sub(1)? };
    Some((start, count))
}

fn parse_header(line: &str) -> Option<HunkHeader> {
    let mut parts = line.strip_prefix("@@ ")?.split(' ');
    let (old_start, old_count) = parse_range(parts.next()?, '-')?;
    let (new_start, new_count) = parse_range(parts.next()?, '+')?;
    (parts.next()? == "@@").then_some(HunkHeader { old_start, old_count, new_start, new_count })
}

/// A line of the text, if it has it, without its line ending.
fn text_line(text: &Text, line: usize) -> Option<String> {
    (line < git_line_count(text)).then(|| text.line_content(line))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Context,
    Removed,
    Added,
}

/// A context, removed or added line of a hunk's body.
struct BodyLine<'a> {
    hunk_index: usize,
    /// Counts every line after the hunk's header, `\ No newline at end of file` lines too.
    body_index: usize,
    patch_line: usize,
    kind: LineKind,
    /// Where the line is, or would be, in the old and in the new text.
    old_line: usize,
    new_line: usize,
    content: &'a str,
}

/// Calls `visit` with each context, removed and added line of the patch's hunks, in order,
/// checking the hunks hold the lines their headers count. File headers before the first hunk
/// are skipped.
fn for_each_body_line<'a>(
    patch: &'a str,
    mut visit: impl FnMut(BodyLine<'a>) -> Result<(), UnifiedDiffError>,
) -> Result<(), UnifiedDiffError> {
    let mut lines = patch.lines().enumerate().skip_while(|(_, line)| !line.starts_with("@@")).peekable();
    let mut hunk_index = 0;

    while let Some((header_line, header)) = lines.next() {
        if !header.starts_with("@@") {
            return Err(UnifiedDiffError::UnexpectedLine { patch_line: header_line });
        }
        let header = parse_header(header).ok_or(UnifiedDiffError::BadHunkHeader { patch_line: header_line })?;
        let (mut old_line, mut new_line) = (header.old_start, header.new_start);
        let (old_end, new_end) = (header.old_start + header.old_count, header.new_start + header.new_count);
        let mut last_line = header_line;

        while old_line < old_end || new_line < new_end {
            let (patch_line, line) = lines.next().ok_or(UnifiedDiffError::TruncatedHunk { patch_line: last_line })?;
            last_line = patch_line;
            let sign = line.chars().next();
            let kind = match sign {
                // Some tools drop the space of an empty context line.
                Some(' ') | None => LineKind::Context,
                Some('-') => LineKind::Removed,
                Some('+') => LineKind::Added,
                Some('\\') => continue, // "\ No newline at end of file"
                Some(_) => return Err(UnifiedDiffError::UnexpectedLine { patch_line }),
            };
            let content = &line[sign.map_or(0, char::len_utf8)..];
            let body_index = patch_line - header_line - 1;
            visit(BodyLine { hunk_index, body_index, patch_line, kind, old_line, new_line, content })?;

            old_line += usize::from(kind != LineKind::Added);
            new_line += usize::from(kind != LineKind::Removed);
            if old_line > old_end || new_line > new_end {
                return Err(UnifiedDiffError::UnexpectedLine { patch_line });
            }
        }
        while lines.next_if(|(_, line)| line.starts_with('\\')).is_some() {}
        hunk_index += 1;
    }
    Ok(())
}

/// The `LineDiff` of Git's unified diff of `old` to `new`. File headers before the first hunk
/// are skipped. Each run of removed and added lines is one hunk: a Git hunk with context lines
/// between its changes gives several. Removed and added lines must be the texts' own; context
/// lines are not checked, since with `-w` they may be either side's.
pub fn unified_diff(patch: &str, old: &Text, new: &Text, options: &DiffOptions) -> Result<LineDiff, UnifiedDiffError> {
    let started_at = Instant::now();
    let mut line_ranges: Vec<(LineRange, LineRange)> = Vec::new();
    // The run of removed and added lines being read: its Git hunk, old lines and new lines.
    let mut change: Option<(usize, LineRange, LineRange)> = None;

    for_each_body_line(patch, |line| {
        let ends_change = |(hunk_index, ..): &(usize, LineRange, LineRange)| {
            line.kind == LineKind::Context || *hunk_index != line.hunk_index
        };
        if let Some((_, old_lines, new_lines)) = change.take_if(|change| ends_change(change)) {
            line_ranges.push((old_lines, new_lines));
        }
        let (text, line_index) = match line.kind {
            LineKind::Context => return Ok(()),
            LineKind::Removed => (old, line.old_line),
            LineKind::Added => (new, line.new_line),
        };
        if text_line(text, line_index).as_deref() != Some(line.content) {
            return Err(UnifiedDiffError::LineMismatch { patch_line: line.patch_line });
        }

        let (_, old_lines, new_lines) = change.get_or_insert((
            line.hunk_index,
            LineRange::new(line.old_line, line.old_line),
            LineRange::new(line.new_line, line.new_line),
        ));
        if line.kind == LineKind::Removed {
            old_lines.end = line.old_line + 1;
        } else {
            new_lines.end = line.new_line + 1;
        }
        Ok(())
    })?;
    line_ranges.extend(change.map(|(_, old_lines, new_lines)| (old_lines, new_lines)));

    let mut line_diff = line_diff_of(old, new, line_ranges.into_iter(), options, started_at);
    // Git may have paired lines whose ending differs (`--ignore-cr-at-eol`, `-w`, `core.autocrlf`).
    line_diff.line_ending_change = line_ending_change(&line_diff, old, new);
    Ok(line_diff)
}

/// Lines picked in one of Git's hunks, numbered as Git prints them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHunkPick {
    /// The hunk's index among the patch's hunks.
    pub hunk_index: usize,
    /// Indices of the picked lines in the hunk's body (the lines after its `@@` header, context
    /// and `\ No newline at end of file` lines included), in Git's order: a change's removed
    /// lines before its added lines.
    pub body_lines: Vec<usize>,
}

/// The removed and added lines of `selection` (`DiffDocument::selected_lines`, say) numbered in
/// the Git patch `unified_diff` read: one `GitHunkPick` per hunk with picked lines, in order.
/// Unchanged lines in the selection are not picked.
pub fn git_hunk_picks(patch: &str, selection: &LineSelection) -> Result<Vec<GitHunkPick>, UnifiedDiffError> {
    let mut picks: Vec<GitHunkPick> = Vec::new();

    for_each_body_line(patch, |line| {
        let is_picked = match line.kind {
            LineKind::Context => false,
            LineKind::Removed => selection.old_lines.contains(&line.old_line),
            LineKind::Added => selection.new_lines.contains(&line.new_line),
        };
        if is_picked {
            match picks.last_mut() {
                Some(pick) if pick.hunk_index == line.hunk_index => pick.body_lines.push(line.body_index),
                _ => picks.push(GitHunkPick { hunk_index: line.hunk_index, body_lines: vec![line.body_index] }),
            }
        }
        Ok(())
    })?;
    Ok(picks)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each hunk's old and new lines, as `(start, end)`.
    type HunkLines = Vec<((usize, usize), (usize, usize))>;

    fn ranges(patch: &str, old: &str, new: &str) -> Result<HunkLines, UnifiedDiffError> {
        let diff = unified_diff(patch, &old.into(), &new.into(), &DiffOptions::default())?;
        Ok(diff.hunks.iter().map(|hunk| ((hunk.old.start, hunk.old.end), (hunk.new.start, hunk.new.end))).collect())
    }

    #[test]
    fn a_zero_context_hunk_is_one_hunk() {
        let patch = "diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n@@ -2 +2,2 @@\n-b\n+x\n+y\n";

        assert_eq!(ranges(patch, "a\nb\nc\n", "a\nx\ny\nc\n"), Ok(vec![((1, 2), (1, 3))]));
    }

    #[test]
    fn context_lines_between_changes_split_a_git_hunk() {
        let patch = "@@ -1,4 +1,4 @@\n-a\n+A\n b\n c\n-d\n+D\n";

        assert_eq!(ranges(patch, "a\nb\nc\nd\n", "A\nb\nc\nD\n"), Ok(vec![((0, 1), (0, 1)), ((3, 4), (3, 4))]));
    }

    #[test]
    fn a_pure_insertion_starts_after_the_line_its_header_names() {
        let patch = "@@ -1,0 +2 @@\n+x\n";

        assert_eq!(ranges(patch, "a\nb\n", "a\nx\nb\n"), Ok(vec![((1, 1), (1, 2))]));
    }

    #[test]
    fn a_new_file_is_inserted_at_its_start() {
        let patch = "--- /dev/null\n+++ b/f\n@@ -0,0 +1,2 @@\n+new\n+file\n";

        assert_eq!(ranges(patch, "", "new\nfile\n"), Ok(vec![((0, 0), (0, 2))]));
    }

    #[test]
    fn a_missing_final_newline_marker_is_not_a_line() {
        let patch = "@@ -2 +2 @@\n-b\n\\ No newline at end of file\n+b\n";

        assert_eq!(ranges(patch, "a\nb", "a\nb\n"), Ok(vec![((1, 2), (1, 2))]));
    }

    #[test]
    fn crlf_lines_match_their_text() {
        let patch = "@@ -1 +1 @@\n-crlf\r\n+crlf\n";

        assert_eq!(ranges(patch, "crlf\r\nline\n", "crlf\nline\n"), Ok(vec![((0, 1), (0, 1))]));
    }

    #[test]
    fn inner_changes_are_computed_on_top() {
        let diff = unified_diff(
            "@@ -1 +1 @@\n-let a = 1;\n+let a = 2;\n",
            &"let a = 1;\n".into(),
            &"let a = 2;\n".into(),
            &DiffOptions::default(),
        );

        assert_eq!(diff.unwrap().hunks[0].inner_changes.len(), 1);
    }

    #[test]
    fn a_removed_line_not_in_the_old_text_is_a_mismatch() {
        let patch = "@@ -1 +1 @@\n-z\n+x\n";

        assert_eq!(ranges(patch, "a\n", "x\n"), Err(UnifiedDiffError::LineMismatch { patch_line: 1 }));
    }

    #[test]
    fn a_hunk_past_the_text_is_a_mismatch() {
        let patch = "@@ -5 +5 @@\n-e\n+x\n";

        assert_eq!(ranges(patch, "a\n", "a\n"), Err(UnifiedDiffError::LineMismatch { patch_line: 1 }));
    }

    #[test]
    fn a_hunk_shorter_than_its_header_is_truncated() {
        let patch = "@@ -1,2 +1,2 @@\n-a\n+x\n";

        assert_eq!(ranges(patch, "a\nb\n", "x\nb\n"), Err(UnifiedDiffError::TruncatedHunk { patch_line: 2 }));
    }

    #[test]
    fn a_second_file_is_unexpected() {
        let patch = "@@ -1 +1 @@\n-a\n+x\ndiff --git a/g b/g\n";

        assert_eq!(ranges(patch, "a\n", "x\n"), Err(UnifiedDiffError::UnexpectedLine { patch_line: 3 }));
    }

    #[test]
    fn a_header_without_its_closing_marker_is_bad() {
        assert_eq!(ranges("@@ -1 +1\n-a\n+x\n", "a\n", "x\n"), Err(UnifiedDiffError::BadHunkHeader { patch_line: 0 }));
    }

    #[test]
    fn a_patch_without_hunks_is_no_change() {
        assert_eq!(ranges("diff --git a/f b/f\nindex 1..1 100644\n", "a\n", "a\n"), Ok(vec![]));
    }

    fn picks(patch: &str, old_lines: &[usize], new_lines: &[usize]) -> Vec<(usize, Vec<usize>)> {
        let selection = LineSelection {
            old_lines: old_lines.iter().copied().collect(),
            new_lines: new_lines.iter().copied().collect(),
        };
        let picks = git_hunk_picks(patch, &selection).unwrap();
        picks.into_iter().map(|pick| (pick.hunk_index, pick.body_lines)).collect()
    }

    #[test]
    fn picked_lines_are_numbered_in_their_git_hunk_body() {
        let patch = "@@ -1,4 +1,4 @@\n-a\n+A\n b\n c\n-d\n+D\n";

        assert_eq!(picks(patch, &[0], &[3]), vec![(0, vec![0, 5])]);
    }

    #[test]
    fn removed_lines_come_before_added_lines() {
        let patch = "@@ -2 +2,2 @@\n-b\n+x\n+y\n";

        assert_eq!(picks(patch, &[1], &[1, 2]), vec![(0, vec![0, 1, 2])]);
    }

    #[test]
    fn picks_in_two_git_hunks_are_two_picks() {
        let patch = "@@ -1 +1 @@\n-a\n+A\n@@ -9 +9 @@\n-i\n+I\n";

        assert_eq!(picks(patch, &[], &[0, 8]), vec![(0, vec![1]), (1, vec![1])]);
    }

    #[test]
    fn unchanged_lines_in_the_selection_are_not_picked() {
        let patch = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";

        assert_eq!(picks(patch, &[0, 2], &[0, 2]), vec![]);
    }

    #[test]
    fn a_missing_final_newline_marker_counts_in_the_body() {
        let patch = "@@ -2 +2 @@\n-b\n\\ No newline at end of file\n+b\n";

        assert_eq!(picks(patch, &[], &[1]), vec![(0, vec![2])]);
    }
}
