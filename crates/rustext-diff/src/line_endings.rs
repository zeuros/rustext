//! Line endings the diff does not show as changes (`DiffOptions::ignore_line_endings`, D51): the
//! diff still says once that they differ, with each side's line endings.

use std::fmt;

use rustext_core::{LineEnding, Text};

use crate::line_diff::{LineDiff, git_line_count};

/// The line endings of a whole text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEndingStyle {
    Lf,
    CrLf,
    /// Some lines end with LF, others with CRLF.
    Mixed,
}

impl LineEndingStyle {
    /// The style of a text's line breaks, `None` when it has none.
    pub fn of(text: &Text) -> Option<Self> {
        let mut has_lf = false;
        let mut has_crlf = false;
        for line in 0..text.last_line() {
            match text.line_ending_of(line) {
                Some(LineEnding::Lf) => has_lf = true,
                Some(LineEnding::CrLf) => has_crlf = true,
                None => {}
            }
            if has_lf && has_crlf {
                return Some(Self::Mixed);
            }
        }
        match (has_lf, has_crlf) {
            (true, _) => Some(Self::Lf),
            (_, true) => Some(Self::CrLf),
            _ => None,
        }
    }
}

impl fmt::Display for LineEndingStyle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Mixed => "mixed",
        })
    }
}

/// Lines the diff calls unchanged although their line ending changed (CRLF ↔ LF), with the line
/// endings of each text, so the diff editor says it once instead of hiding it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineEndingChange {
    pub old: LineEndingStyle,
    pub new: LineEndingStyle,
    /// Unchanged lines whose line ending differs.
    pub line_count: usize,
}

impl LineEndingChange {
    /// "Line endings differ: CRLF → LF (12 lines not marked as changed)".
    pub fn label(&self) -> String {
        let lines = if self.line_count == 1 { "line" } else { "lines" };
        format!("Line endings differ: {} → {} ({} {lines} not marked as changed)", self.old, self.new, self.line_count)
    }
}

/// The line endings the diff leaves out: its unchanged lines whose line ending differs on the two
/// sides. `None` when there are none, whatever the texts' styles (a changed ending inside a hunk
/// is shown with its line).
pub fn line_ending_change(diff: &LineDiff, old: &Text, new: &Text) -> Option<LineEndingChange> {
    let mut line_count = 0;
    let mut count_unchanged = |old_lines: std::ops::Range<usize>, new_start: usize| {
        line_count += old_lines
            .enumerate()
            .filter(|&(offset, old_line)| old.line_ending_of(old_line) != new.line_ending_of(new_start + offset))
            .count();
    };

    let (mut old_line, mut new_line) = (0, 0);
    for hunk in &diff.hunks {
        count_unchanged(old_line..hunk.old.start, new_line);
        (old_line, new_line) = (hunk.old.end, hunk.new.end);
    }
    count_unchanged(old_line..git_line_count(old), new_line);

    if line_count == 0 {
        return None;
    }
    let (old_style, new_style) = (LineEndingStyle::of(old)?, LineEndingStyle::of(new)?);
    Some(LineEndingChange { old: old_style, new: new_style, line_count })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line_diff::{DiffOptions, diff_lines};

    fn ignoring_line_endings(old: &str, new: &str) -> LineDiff {
        let options = DiffOptions { ignore_line_endings: true, ..DiffOptions::default() };
        diff_lines(&Text::new(old), &Text::new(new), &options)
    }

    #[test]
    fn styles_of_texts() {
        assert_eq!(LineEndingStyle::of(&Text::new("a\nb")), Some(LineEndingStyle::Lf));
        assert_eq!(LineEndingStyle::of(&Text::new("a\r\nb\r\n")), Some(LineEndingStyle::CrLf));
        assert_eq!(LineEndingStyle::of(&Text::new("a\r\nb\n")), Some(LineEndingStyle::Mixed));
        assert_eq!(LineEndingStyle::of(&Text::new("a")), None);
    }

    #[test]
    fn counts_the_unchanged_lines_whose_ending_changed() {
        let diff = ignoring_line_endings("a\r\nb\r\nc\r\n", "a\nB\nc\n");

        let change = diff.line_ending_change.expect("line endings differ");
        assert_eq!(change, LineEndingChange { old: LineEndingStyle::CrLf, new: LineEndingStyle::Lf, line_count: 2 });
    }

    #[test]
    fn names_mixed_line_endings() {
        let diff = ignoring_line_endings("a\r\nb\n", "a\nb\n");

        let change = diff.line_ending_change.expect("line endings differ");
        assert_eq!((change.old, change.new, change.line_count), (LineEndingStyle::Mixed, LineEndingStyle::Lf, 1));
    }

    #[test]
    fn no_change_when_the_endings_are_alike() {
        assert_eq!(ignoring_line_endings("a\r\nb\r\n", "a\r\nB\r\n").line_ending_change, None);
    }

    #[test]
    fn no_change_when_the_differing_endings_are_in_hunks() {
        let diff = diff_lines(&Text::new("a\r\nb\n"), &Text::new("a\nb\n"), &DiffOptions::default());

        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(line_ending_change(&diff, &Text::new("a\r\nb\n"), &Text::new("a\nb\n")), None);
    }

    #[test]
    fn found_in_a_diff_given_by_the_host() {
        let (old, new) = (Text::new("a\r\nb\r\n"), Text::new("a\nb\n"));
        let diff = LineDiff { old_line_count: 2, new_line_count: 2, ..LineDiff::default() };

        assert_eq!(line_ending_change(&diff, &old, &new).map(|change| change.line_count), Some(2));
    }

    #[test]
    fn label_names_both_styles_and_the_line_count() {
        let change = LineEndingChange { old: LineEndingStyle::CrLf, new: LineEndingStyle::Lf, line_count: 1 };

        assert_eq!(change.label(), "Line endings differ: CRLF → LF (1 line not marked as changed)");
    }
}
