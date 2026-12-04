//! Git's unified diff of one file (`git diff`, any `-U` context, `-w` included) to a `LineDiff`, so
//! a diff editor shows exactly Git's hunks (DECISIONS D41). Inner changes and moves are computed
//! on top, as `diff_lines` does.

use std::fmt;
use std::time::Instant;

use rustext_core::Text;

use crate::line_diff::{DiffOptions, LineDiff, LineRange, git_line_count, line_diff_of};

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

/// The `LineDiff` of Git's unified diff of `old` to `new`. File headers before the first hunk
/// are skipped. Each run of removed and added lines is one hunk: a Git hunk with context lines
/// between its changes gives several. Removed and added lines must be the texts' own; context
/// lines are not checked, since with `-w` they may be either side's.
pub fn unified_diff(patch: &str, old: &Text, new: &Text, options: &DiffOptions) -> Result<LineDiff, UnifiedDiffError> {
    let started_at = Instant::now();
    let mut line_ranges: Vec<(LineRange, LineRange)> = Vec::new();
    let mut lines = patch.lines().enumerate().skip_while(|(_, line)| !line.starts_with("@@")).peekable();

    while let Some((header_line, header)) = lines.next() {
        if !header.starts_with("@@") {
            return Err(UnifiedDiffError::UnexpectedLine { patch_line: header_line });
        }
        let header = parse_header(header).ok_or(UnifiedDiffError::BadHunkHeader { patch_line: header_line })?;
        let (mut old_line, mut new_line) = (header.old_start, header.new_start);
        let (old_end, new_end) = (header.old_start + header.old_count, header.new_start + header.new_count);
        let mut change: Option<(usize, usize)> = None;
        let mut last_line = header_line;

        while old_line < old_end || new_line < new_end {
            let (patch_line, line) = lines.next().ok_or(UnifiedDiffError::TruncatedHunk { patch_line: last_line })?;
            last_line = patch_line;
            let mismatch = UnifiedDiffError::LineMismatch { patch_line };
            let kind = line.chars().next();
            let content = &line[kind.map_or(0, char::len_utf8)..];
            match kind {
                // Some tools drop the space of an empty context line.
                Some(' ') | None => {
                    if let Some((old_start, new_start)) = change.take() {
                        line_ranges.push((LineRange::new(old_start, old_line), LineRange::new(new_start, new_line)));
                    }
                    old_line += 1;
                    new_line += 1;
                }
                Some(sign @ ('-' | '+')) => {
                    let is_removed = sign == '-';
                    let (text, line_index) = if is_removed { (old, old_line) } else { (new, new_line) };
                    if text_line(text, line_index).as_deref() != Some(content) {
                        return Err(mismatch);
                    }
                    change.get_or_insert((old_line, new_line));
                    if is_removed { old_line += 1 } else { new_line += 1 }
                }
                Some('\\') => {} // "\ No newline at end of file"
                _ => return Err(UnifiedDiffError::UnexpectedLine { patch_line }),
            }
            if old_line > old_end || new_line > new_end {
                return Err(UnifiedDiffError::UnexpectedLine { patch_line });
            }
        }
        if let Some((old_start, new_start)) = change {
            line_ranges.push((LineRange::new(old_start, old_line), LineRange::new(new_start, new_line)));
        }
        while lines.next_if(|(_, line)| line.starts_with('\\')).is_some() {}
    }

    Ok(line_diff_of(old, new, line_ranges.into_iter(), options, started_at))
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
}
