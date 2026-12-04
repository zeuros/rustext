//! Diff computation for the rustext diff editor (DECISIONS D14): line hunks with inner word
//! changes, side-by-side and inline row layouts, collapsed unchanged regions, and patches of
//! selected lines for staging with git; Git's own unified diffs read as a `LineDiff`; files with conflict markers read as a merge.

pub mod conflict_markers;
pub mod display;
pub mod layout;
pub mod line_diff;
pub mod line_endings;
pub mod merge;
pub mod moves;
pub mod patch;
pub mod unified;

pub use conflict_markers::{
    ConflictLabels, ConflictMarkerError, DEFAULT_CONFLICT_MARKER_SIZE, MarkedMerge, parse_conflict_markers,
};
pub use display::{
    Collapsing, DiffColors, ReadLine, ReadLineKind, WrapPoints, hunk_read_lines, inline_layout,
    inner_change_decorations, move_code_lenses, side_by_side_layouts,
};
pub use layout::{
    CollapseOptions, DiffRow, InlineRow, RowKind, Segment, SideBySideRow, collapse_unchanged, inline_rows,
    side_by_side_rows,
};
pub use line_diff::{DiffOptions, Hunk, InnerChange, LineDiff, LineRange, diff_lines};
pub use line_endings::{LineEndingChange, LineEndingStyle, line_ending_change};
pub use moves::MovedBlock;
pub use patch::{LineSelection, PatchDirection, build_patch};
pub use unified::{GitHunkPick, UnifiedDiffError, git_hunk_picks, unified_diff};
