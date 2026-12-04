//! The merge editor: "ours" and "theirs" side by side with aligned rows, the editable result
//! below, and accept actions per conflict or per line (VS Code's merge editor, gitgud's and
//! GitCraft's conflict views). The model is `rustext_diff::merge`.

mod region_text;
mod scroll;
mod toolbar;
mod widget;

use rustext_core::change::{Bias, Change, ChangeSet};
use rustext_core::history::EditKind;
use rustext_core::{Command, EditingConfig, EditorState, Selections, Text, Transaction};
use rustext_diff::merge::{
    LinePicks, MergeInput, MergeRegion, MergeSide, RegionKind, Resolution, merge_regions, merged_text, picked_lines,
    resolved_region,
};

use crate::code_editor::EditorView;

pub use region_text::RegionChoice;
pub use widget::{MergeEditor, MergeResponse};

/// A merge being resolved: the three inputs, the regions, and the result being written.
pub struct MergeDocument {
    input: MergeInput,
    regions: Vec<MergeRegion>,
    /// What was chosen per region; `None` keeps the default (non-conflicting changes taken,
    /// conflicts showing the base).
    choices: Vec<Option<RegionChoice>>,
    /// The host's note on each region, shown above it in the result.
    region_notes: Vec<Option<String>>,
    /// How many times a resolution, picked lines or a text was chosen; part of `revision`.
    choice_count: u64,
    /// Char offsets of each region in the result; they follow edits of the result.
    result_ranges: Vec<(usize, usize)>,
    pub ours: EditorState,
    pub theirs: EditorState,
    pub result: EditorState,
    /// Each editor's view; a host's Find button opens the result's find widget with
    /// `result_view.open_find(&result, shows_replace)`.
    pub ours_view: EditorView,
    pub theirs_view: EditorView,
    pub result_view: EditorView,
    current_conflict: Option<usize>,
    /// The inputs' and the result's vertical scroll after the last sync, to see which one the
    /// user scrolled since.
    synced_scroll: (f32, f32),
}

impl MergeDocument {
    pub fn new(base: &str, ours: &str, theirs: &str) -> Self {
        let input = MergeInput { base: Text::new(base), ours: Text::new(ours), theirs: Text::new(theirs) };
        let regions = merge_regions(&input);
        Self::with_regions(input, regions)
    }

    /// A merge whose regions the host has, such as a file with conflict markers read by
    /// `rustext_diff::parse_conflict_markers`. They must cover the whole base in order.
    pub fn with_regions(input: MergeInput, regions: Vec<MergeRegion>) -> Self {
        let resolutions: Vec<Resolution> = regions.iter().map(|region| region.kind.default_resolution()).collect();

        let mut result_ranges = Vec::with_capacity(regions.len());
        let mut offset = 0;
        for (region, &resolution) in regions.iter().zip(&resolutions) {
            let region_len = resolved_region(&input, region, resolution).chars().count();
            result_ranges.push((offset, offset + region_len));
            offset += region_len;
        }
        let read_only = EditingConfig { read_only: true, ..EditingConfig::default() };
        let mut document = Self {
            result: EditorState::new(&merged_text(&input, &regions, &resolutions)),
            ours: EditorState::with_text(input.ours.clone()).with_config(read_only.clone()),
            theirs: EditorState::with_text(input.theirs.clone()).with_config(read_only),
            choices: vec![None; regions.len()],
            region_notes: vec![None; regions.len()],
            choice_count: 0,
            result_ranges,
            regions,
            input,
            ours_view: EditorView::default(),
            theirs_view: EditorView::default(),
            result_view: EditorView::default(),
            current_conflict: None,
            synced_scroll: (0.0, 0.0),
        };
        document.current_conflict = document.conflict_indexes().first().copied();
        document
    }

    pub fn regions(&self) -> &[MergeRegion] {
        &self.regions
    }

    /// Indexes (in `regions`) of the conflicts.
    pub fn conflict_indexes(&self) -> Vec<usize> {
        self.regions
            .iter()
            .enumerate()
            .filter(|(_, region)| region.kind == RegionKind::Conflict)
            .map(|(index, _)| index)
            .collect()
    }

    pub fn unresolved_conflict_count(&self) -> usize {
        self.conflict_indexes().into_iter().filter(|&index| self.choices[index].is_none()).count()
    }

    pub fn current_conflict(&self) -> Option<usize> {
        self.current_conflict
    }

    /// The resolution chosen for a region; `None` for picked lines that are not a whole side and
    /// for text the host set.
    pub fn resolution(&self, region_index: usize) -> Option<Resolution> {
        match &self.choices[region_index] {
            Some(RegionChoice::Resolution(resolution)) => Some(*resolution),
            Some(RegionChoice::Lines(_) | RegionChoice::Text) | None => None,
        }
    }

    /// The lines picked in a region, also when a resolution taking whole sides was chosen;
    /// `None` when nothing was chosen, `Base`, `TheirsThenOurs`, or text the host set.
    pub fn line_picks(&self, region_index: usize) -> Option<LinePicks> {
        match &self.choices[region_index] {
            Some(RegionChoice::Lines(picks)) => Some(picks.clone()),
            Some(RegionChoice::Resolution(resolution)) => {
                LinePicks::of_resolution(&self.regions[region_index], *resolution)
            }
            Some(RegionChoice::Text) | None => None,
        }
    }

    pub fn result_text(&self) -> String {
        self.result.text().to_string()
    }

    /// Grows every time the result's text or a choice for a region (a resolution, picked lines, a
    /// text set by the host)
    /// changes, including undo, redo and edits made through `result`: a cache key for what the
    /// host derives from the merge. Replace the result's text with `result.set_text`, not with a
    /// new `EditorState`, which would start its text revision again from zero.
    pub fn revision(&self) -> u64 {
        self.result.text_revision() + self.choice_count
    }

    /// Replaces a region's text in the result with `resolution`.
    pub fn accept(&mut self, region_index: usize, resolution: Resolution) {
        let replacement = resolved_region(&self.input, &self.regions[region_index], resolution);
        self.replace_region(region_index, replacement);
        self.choices[region_index] = Some(RegionChoice::Resolution(resolution));
        self.choice_count += 1;
    }

    /// Replaces a region's text in the result with its picked lines: ours', then theirs'.
    /// Picks taking whole sides are that resolution (`Ours`, `Theirs`, `OursThenTheirs`).
    pub fn accept_lines(&mut self, region_index: usize, picks: LinePicks) {
        let region = self.regions[region_index];
        if let Some(resolution) = picks.as_resolution(&region) {
            return self.accept(region_index, resolution);
        }
        self.replace_region(region_index, picked_lines(&self.input, &region, &picks));
        self.choices[region_index] = Some(RegionChoice::Lines(picks));
        self.choice_count += 1;
    }

    /// Picks or unpicks one line of a region (its index in the region's lines of that side),
    /// keeping the other picks: those of the region's resolution when it takes whole sides,
    /// none otherwise.
    pub fn pick_line(&mut self, region_index: usize, side: MergeSide, line_index: usize, picked: bool) {
        let mut picks = self.line_picks(region_index).unwrap_or_else(|| LinePicks::none(&self.regions[region_index]));
        picks.set(side, line_index, picked);
        self.accept_lines(region_index, picks);
    }

    /// The region holding a line of one side, and the line's index in it.
    pub fn region_of_side_line(&self, side: MergeSide, line: usize) -> Option<(usize, usize)> {
        self.regions.iter().enumerate().find_map(|(index, region)| {
            let range = match side {
                MergeSide::Ours => region.ours,
                MergeSide::Theirs => region.theirs,
            };
            range.contains(line).then(|| (index, line - range.start))
        })
    }

    fn replace_region(&mut self, region_index: usize, replacement: String) {
        let (start, end) = self.result_ranges[region_index];
        let replacement_len = replacement.chars().count();
        let changes = ChangeSet::single(Change::new(start, end, replacement));
        let transaction = Transaction {
            changes,
            selections: Selections::cursor(start),
            kind: EditKind::Other,
            auto_closed_offsets: Vec::new(),
        };
        let outcome = self.result.execute(Command::Apply(transaction));
        for changes in &outcome.applied_changes {
            self.map_result_ranges(changes);
        }
        self.result_ranges[region_index] = (start, start + replacement_len);
    }

    /// Accepts one side for every conflict.
    pub fn accept_all(&mut self, resolution: Resolution) {
        for index in self.conflict_indexes() {
            self.accept(index, resolution);
        }
    }

    /// Moves to the next (or previous) conflict, wrapping, and shows it in the three editors.
    pub fn go_to_conflict(&mut self, forward: bool) {
        let conflicts = self.conflict_indexes();
        if conflicts.is_empty() {
            return;
        }
        let next = match self.current_conflict.and_then(|current| conflicts.iter().position(|&index| index == current))
        {
            Some(position) if forward => conflicts[(position + 1) % conflicts.len()],
            Some(position) => conflicts[(position + conflicts.len() - 1) % conflicts.len()],
            None => conflicts[0],
        };
        self.current_conflict = Some(next);
        self.reveal_region(next);
    }

    fn reveal_region(&mut self, region_index: usize) {
        let region = self.regions[region_index];
        let (result_start, _) = self.result_ranges[region_index];
        let ours_offset = self.ours.text().line_start(region.ours.start);
        let theirs_offset = self.theirs.text().line_start(region.theirs.start);
        self.ours.execute(Command::SetSelections(Selections::cursor(ours_offset)));
        self.theirs.execute(Command::SetSelections(Selections::cursor(theirs_offset)));
        self.result.execute(Command::SetSelections(Selections::cursor(result_start)));
        self.ours_view.reveal_cursor();
        self.theirs_view.reveal_cursor();
        self.result_view.reveal_cursor();
    }

    fn map_result_ranges(&mut self, changes: &ChangeSet) {
        for range in &mut self.result_ranges {
            let start = changes.map_offset(range.0, Bias::Before);
            *range = (start, changes.map_offset(range.1, Bias::Before).max(start));
        }
    }

    /// The region holding a result offset.
    fn region_at_result_offset(&self, offset: usize) -> Option<usize> {
        self.result_ranges.iter().position(|&(start, end)| start <= offset && offset < end.max(start + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_lines_replace_the_conflict_in_the_result() {
        let mut document = MergeDocument::new("a\nx\nb\n", "a\no1\no2\nb\n", "a\nt1\nt2\nb\n");
        let conflict = document.conflict_indexes()[0];

        document.pick_line(conflict, MergeSide::Theirs, 1, true);
        document.pick_line(conflict, MergeSide::Ours, 0, true);

        assert_eq!(document.result_text(), "a\no1\nt2\nb\n");
        assert_eq!(document.unresolved_conflict_count(), 0);
        assert_eq!(document.resolution(conflict), None);
    }

    #[test]
    fn unpicking_a_line_of_an_accepted_side_keeps_the_others() {
        let mut document = MergeDocument::new("a\nx\n", "a\no1\no2\n", "a\nt1\n");
        let conflict = document.conflict_indexes()[0];
        document.accept(conflict, Resolution::Ours);

        document.pick_line(conflict, MergeSide::Ours, 0, false);

        assert_eq!(document.result_text(), "a\no2\n");
    }

    #[test]
    fn picking_every_line_of_a_side_is_accepting_it() {
        let mut document = MergeDocument::new("a\nx\n", "a\no1\n", "a\nt1\nt2\n");
        let conflict = document.conflict_indexes()[0];

        document.pick_line(conflict, MergeSide::Theirs, 0, true);
        document.pick_line(conflict, MergeSide::Theirs, 1, true);

        assert_eq!(document.resolution(conflict), Some(Resolution::Theirs));
        assert_eq!(document.result_text(), "a\nt1\nt2\n");
    }

    #[test]
    fn accepting_resolutions_rewrites_the_result() {
        let mut document = MergeDocument::new("a\nx\nb\ny\nc\n", "a\nX1\nb\ny\nc\n", "a\nX2\nb\nY\nc\n");
        assert_eq!(document.result_text(), "a\nx\nb\nY\nc\n");
        assert_eq!(document.unresolved_conflict_count(), 1);

        let conflict = document.conflict_indexes()[0];
        document.accept(conflict, Resolution::OursThenTheirs);
        assert_eq!(document.result_text(), "a\nX1\nX2\nb\nY\nc\n");
        assert_eq!(document.unresolved_conflict_count(), 0);

        document.accept(conflict, Resolution::Theirs);
        assert_eq!(document.result_text(), "a\nX2\nb\nY\nc\n");
    }

    #[test]
    fn regions_follow_manual_edits_of_the_result() {
        let mut document = MergeDocument::new("top\nx\n", "top\nours\n", "top\ntheirs\n");
        document.result.execute(Command::SetSelections(Selections::cursor(0)));
        let outcome = document.result.execute(Command::Type("// note\n".into()));
        for changes in &outcome.applied_changes {
            document.map_result_ranges(changes);
        }

        let conflict = document.conflict_indexes()[0];
        document.accept(conflict, Resolution::Ours);

        assert_eq!(document.result_text(), "// note\ntop\nours\n");
    }

    #[test]
    fn revision_grows_when_a_resolution_is_chosen() {
        let mut document = MergeDocument::new("x\n", "ours\n", "theirs\n");
        let before = document.revision();

        document.accept(document.conflict_indexes()[0], Resolution::Ours);

        assert!(document.revision() > before);
    }

    #[test]
    fn revision_grows_when_choosing_a_resolution_leaves_the_text_as_it_was() {
        let mut document = MergeDocument::new("x\n", "ours\n", "theirs\n");
        let conflict = document.conflict_indexes()[0];
        document.accept(conflict, Resolution::Ours);
        let before = (document.revision(), document.result_text());

        document.accept(conflict, Resolution::OursThenTheirs);
        document.accept(conflict, Resolution::Ours);

        assert_eq!(document.result_text(), before.1);
        assert!(document.revision() > before.0);
    }

    #[test]
    fn revision_grows_on_edits_and_undo_of_the_result() {
        let mut document = MergeDocument::new("x\n", "ours\n", "theirs\n");
        let initial = document.revision();

        document.result.execute(Command::Type("// note\n".into()));
        let edited = document.revision();
        document.result.execute(Command::Undo);

        assert!(edited > initial);
        assert!(document.revision() > edited);
    }

    #[test]
    fn revision_stays_when_only_the_selection_moves() {
        let mut document = MergeDocument::new("x\n", "ours\n", "theirs\n");
        let before = document.revision();

        document.go_to_conflict(true);
        document.result.execute(Command::SetSelections(Selections::cursor(2)));

        assert_eq!(document.revision(), before);
    }

    #[test]
    fn revision_grows_when_a_line_is_picked() {
        let mut document = MergeDocument::new("x\n", "o1\no2\n", "theirs\n");
        let before = document.revision();

        document.pick_line(document.conflict_indexes()[0], MergeSide::Ours, 1, true);

        assert!(document.revision() > before);
    }
}
