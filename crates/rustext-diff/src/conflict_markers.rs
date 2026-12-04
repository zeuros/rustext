//! A file with Git's conflict markers read back into a merge (DECISIONS D48): the lines outside
//! conflicts are unchanged regions shared by the three texts, and each `<<<<<<<` … `>>>>>>>` block
//! is a conflict region, with its `|||||||` base section when the file has one (`merge.conflictStyle
//! diff3` or `zdiff3`). The marker length is the file's `conflict-marker-size` attribute.

use std::fmt;

use rustext_core::Text;

use crate::line_diff::LineRange;
use crate::merge::{MergeInput, MergeRegion, RegionKind};

/// The marker length Git uses when the `conflict-marker-size` attribute is not set.
pub const DEFAULT_CONFLICT_MARKER_SIZE: usize = 7;

/// The labels written after one conflict's markers (`<<<<<<< HEAD`, `>>>>>>> feature`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ConflictLabels {
    pub ours: String,
    /// `None` when the conflict has no base section: its base is then empty.
    pub base: Option<String>,
    pub theirs: String,
}

/// A merge read from a file with conflict markers.
#[derive(Clone, Debug)]
pub struct MarkedMerge {
    pub input: MergeInput,
    /// Covering the whole base in order, as `merge_regions` gives them.
    pub regions: Vec<MergeRegion>,
    /// One per conflict region, in order.
    pub labels: Vec<ConflictLabels>,
}

/// Why a file's conflict markers don't nest as Git writes them. Lines are counted from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictMarkerError {
    /// A marker where the conflict it is in can't have one (a second `=======`, a `<<<<<<<` inside
    /// a conflict): the marker size is wrong, or the file was edited by hand.
    UnexpectedMarker { line: usize },
    /// A conflict whose `>>>>>>>` is missing; `line` is its `<<<<<<<`.
    UnterminatedConflict { line: usize },
}

impl fmt::Display for ConflictMarkerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedMarker { line } => write!(formatter, "unexpected conflict marker at line {}", line + 1),
            Self::UnterminatedConflict { line } => {
                write!(formatter, "conflict at line {} has no end marker", line + 1)
            }
        }
    }
}

impl std::error::Error for ConflictMarkerError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Ours,
    Base,
    Separator,
    Theirs,
}

/// The marker a line (without its line ending) is, and its label: `marker_size` copies of the
/// marker's character, then the end of the line or whitespace, as Git's rerere reads them.
fn marker(line: &str, marker_size: usize) -> Option<(Marker, &str)> {
    let (kind, character) = match line.chars().next()? {
        '<' => (Marker::Ours, '<'),
        '|' => (Marker::Base, '|'),
        '=' => (Marker::Separator, '='),
        '>' => (Marker::Theirs, '>'),
        _ => return None,
    };
    let rest = line.get(marker_size..)?;
    if !line[..marker_size].chars().all(|c| c == character) {
        return None;
    }
    match rest.chars().next() {
        None => Some((kind, "")),
        Some(next) if next.is_whitespace() => Some((kind, rest.trim())),
        Some(_) => None,
    }
}

/// Which section of the file the lines being read belong to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Outside,
    Ours,
    Base,
    Theirs,
}

/// The three texts being rebuilt, their line counts, and where the current region started.
#[derive(Default)]
struct Builder {
    texts: [String; 3],
    line_counts: [usize; 3],
    region_starts: [usize; 3],
    regions: Vec<MergeRegion>,
}

const BASE: usize = 0;
const OURS: usize = 1;
const THEIRS: usize = 2;

impl Builder {
    fn push_line(&mut self, text_index: usize, line: &str) {
        self.texts[text_index].push_str(line);
        self.line_counts[text_index] += 1;
    }

    /// Ends the current region (if it has lines) and starts the next one where it ends.
    fn end_region(&mut self, kind: RegionKind) {
        let range = |index: usize| LineRange::new(self.region_starts[index], self.line_counts[index]);
        let region = MergeRegion { base: range(BASE), ours: range(OURS), theirs: range(THEIRS), kind };
        if kind == RegionKind::Conflict || !region.base.is_empty() {
            self.regions.push(region);
        }
        self.region_starts = self.line_counts;
    }
}

/// Reads a file with Git's conflict markers of `marker_size` characters (0 means Git's default,
/// 7) into the three texts and the regions of a merge: lines outside conflicts are in all three
/// texts, each section of a conflict only in its own text. A conflict without a base section has an empty
/// base. `=======` and `|||||||` lines outside conflicts are text (a Markdown heading underline).
pub fn parse_conflict_markers(text: &str, marker_size: usize) -> Result<MarkedMerge, ConflictMarkerError> {
    let marker_size = if marker_size == 0 { DEFAULT_CONFLICT_MARKER_SIZE } else { marker_size };
    let mut builder = Builder::default();
    let mut labels = Vec::new();
    let mut section = Section::Outside;
    let mut conflict_line = 0;
    let mut conflict_labels = ConflictLabels::default();

    for (line_index, raw_line) in text.split_inclusive('\n').enumerate() {
        let content = raw_line.strip_suffix('\n').map_or(raw_line, |line| line.strip_suffix('\r').unwrap_or(line));
        let unexpected = Err(ConflictMarkerError::UnexpectedMarker { line: line_index });
        match (section, marker(content, marker_size)) {
            (Section::Outside, Some((Marker::Ours, label))) => {
                builder.end_region(RegionKind::Unchanged);
                conflict_line = line_index;
                conflict_labels = ConflictLabels { ours: label.to_string(), ..ConflictLabels::default() };
                section = Section::Ours;
            }
            (Section::Outside, Some((Marker::Theirs, _)))
            | (Section::Ours | Section::Base | Section::Theirs, Some((Marker::Ours, _))) => {
                return unexpected;
            }
            (Section::Outside, _) => {
                for text_index in [BASE, OURS, THEIRS] {
                    builder.push_line(text_index, raw_line);
                }
            }
            (Section::Ours, Some((Marker::Base, label))) => {
                conflict_labels.base = Some(label.to_string());
                section = Section::Base;
            }
            (Section::Ours | Section::Base, Some((Marker::Separator, _))) => section = Section::Theirs,
            (Section::Theirs, Some((Marker::Theirs, label))) => {
                conflict_labels.theirs = label.to_string();
                labels.push(std::mem::take(&mut conflict_labels));
                builder.end_region(RegionKind::Conflict);
                section = Section::Outside;
            }
            (_, Some(_)) => return unexpected,
            (Section::Ours, None) => builder.push_line(OURS, raw_line),
            (Section::Base, None) => builder.push_line(BASE, raw_line),
            (Section::Theirs, None) => builder.push_line(THEIRS, raw_line),
        }
    }
    if section != Section::Outside {
        return Err(ConflictMarkerError::UnterminatedConflict { line: conflict_line });
    }

    builder.end_region(RegionKind::Unchanged);
    if builder.regions.is_empty() {
        builder.regions.push(MergeRegion {
            base: LineRange::new(0, 0),
            ours: LineRange::new(0, 0),
            theirs: LineRange::new(0, 0),
            kind: RegionKind::Unchanged,
        });
    }
    let [base, ours, theirs] = builder.texts;
    let input = MergeInput { base: Text::new(&base), ours: Text::new(&ours), theirs: Text::new(&theirs) };
    Ok(MarkedMerge { input, regions: builder.regions, labels })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{Resolution, lines, merged_text};

    fn parsed(text: &str) -> MarkedMerge {
        parse_conflict_markers(text, DEFAULT_CONFLICT_MARKER_SIZE).unwrap()
    }

    fn kinds(merge: &MarkedMerge) -> Vec<RegionKind> {
        merge.regions.iter().map(|region| region.kind).collect()
    }

    fn resolved(merge: &MarkedMerge, conflict_resolution: Resolution) -> String {
        let resolutions: Vec<Resolution> = merge
            .regions
            .iter()
            .map(|region| if region.kind == RegionKind::Conflict { conflict_resolution } else { Resolution::Base })
            .collect();
        merged_text(&merge.input, &merge.regions, &resolutions)
    }

    #[test]
    fn a_conflict_splits_into_ours_and_theirs_between_shared_lines() {
        let merge = parsed("a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\nb\n");

        assert_eq!(kinds(&merge), vec![RegionKind::Unchanged, RegionKind::Conflict, RegionKind::Unchanged]);
        assert_eq!(merge.input.ours.to_string(), "a\nours\nb\n");
        assert_eq!(merge.input.theirs.to_string(), "a\ntheirs\nb\n");
        assert_eq!(merge.input.base.to_string(), "a\nb\n");
        let conflict = merge.regions[1];
        assert_eq!(
            (conflict.base, conflict.ours, conflict.theirs),
            (LineRange::new(1, 1), LineRange::new(1, 2), LineRange::new(1, 2))
        );
        assert_eq!(merge.labels, vec![ConflictLabels { ours: "HEAD".into(), base: None, theirs: "feature".into() }]);
    }

    #[test]
    fn a_base_section_is_the_conflicts_base() {
        let merge = parsed("<<<<<<< ours\nO\n||||||| merged common ancestors\nB1\nB2\n=======\nT\n>>>>>>> theirs\n");

        let conflict = merge.regions[0];
        assert_eq!(lines(&merge.input.base, conflict.base), "B1\nB2\n");
        assert_eq!(merge.labels[0].base.as_deref(), Some("merged common ancestors"));
    }

    #[test]
    fn resolving_every_conflict_gives_one_side_with_the_shared_lines() {
        let merge = parsed(
            "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\nb\n<<<<<<< HEAD\n=======\nx\n>>>>>>> feature\n",
        );

        assert_eq!(resolved(&merge, Resolution::Ours), "a\nours\nb\n");
        assert_eq!(resolved(&merge, Resolution::Theirs), "a\ntheirs\nb\nx\n");
    }

    #[test]
    fn markers_of_another_size_are_text() {
        let text = "<<<<<<<<< HEAD\n=======\nours\n=========\ntheirs\n>>>>>>>>> feature\n";

        let merge = parse_conflict_markers(text, 9).unwrap();

        assert_eq!(merge.input.ours.to_string(), "=======\nours\n");
        assert_eq!(merge.input.theirs.to_string(), "theirs\n");
    }

    #[test]
    fn a_marker_followed_by_more_marker_characters_is_text() {
        let merge = parsed("<<<<<<<< not a marker\n========\n");

        assert_eq!(kinds(&merge), vec![RegionKind::Unchanged]);
    }

    #[test]
    fn separators_outside_conflicts_are_text() {
        let merge = parsed("Title\n=======\n|||||||\n");

        assert_eq!(kinds(&merge), vec![RegionKind::Unchanged]);
        assert_eq!(merge.input.base.to_string(), "Title\n=======\n|||||||\n");
    }

    #[test]
    fn markers_with_crlf_line_endings_are_read() {
        let merge = parsed("<<<<<<< HEAD\r\nours\r\n=======\r\ntheirs\r\n>>>>>>> feature\r\n");

        assert_eq!(merge.input.ours.to_string(), "ours\r\n");
        assert_eq!(merge.labels[0].theirs, "feature");
    }

    #[test]
    fn a_marker_size_of_zero_is_gits_default() {
        let merge = parse_conflict_markers("<<<<<<<\na\n=======\nb\n>>>>>>>\n", 0).unwrap();

        assert_eq!(kinds(&merge), vec![RegionKind::Conflict]);
    }

    #[test]
    fn a_conflict_without_end_marker_is_an_error() {
        let error = parse_conflict_markers("a\n<<<<<<< HEAD\nours\n=======\n", 7).unwrap_err();

        assert_eq!(error, ConflictMarkerError::UnterminatedConflict { line: 1 });
    }

    #[test]
    fn a_second_separator_is_an_error() {
        let error = parse_conflict_markers("<<<<<<< HEAD\n=======\n=======\n>>>>>>> x\n", 7).unwrap_err();

        assert_eq!(error, ConflictMarkerError::UnexpectedMarker { line: 2 });
    }

    #[test]
    fn an_end_marker_outside_a_conflict_is_an_error() {
        let error = parse_conflict_markers("a\n>>>>>>> feature\n", 7).unwrap_err();

        assert_eq!(error, ConflictMarkerError::UnexpectedMarker { line: 1 });
    }

    #[test]
    fn an_empty_file_is_one_empty_unchanged_region() {
        let merge = parsed("");

        assert_eq!(kinds(&merge), vec![RegionKind::Unchanged]);
        assert!(merge.labels.is_empty());
    }

    #[test]
    fn a_last_line_without_line_ending_is_kept() {
        let merge = parsed("<<<<<<< a\nx\n=======\ny\n>>>>>>> b\nend");

        assert_eq!(merge.input.ours.to_string(), "x\nend");
        assert_eq!(merge.regions[1].base, LineRange::new(0, 1));
    }
}
