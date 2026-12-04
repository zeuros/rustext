//! What the host writes into a merge (D47): a region's text in the result (an AI suggestion, a
//! fix of its own) and a note on a region, shown as a code lens above it in the result.

use rustext_core::change::{Change, ChangeSet};
use rustext_core::history::EditKind;
use rustext_core::services::CodeLens;
use rustext_core::{Command, Transaction};
use rustext_diff::merge::{LinePicks, Resolution};

use super::MergeDocument;

/// How a region's text in the result was decided.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RegionChoice {
    /// A side, the base, or both sides in an order (`MergeDocument::accept`).
    Resolution(Resolution),
    /// Lines picked from each side, not a whole side (`MergeDocument::accept_lines`).
    Lines(LinePicks),
    /// Text the host set (`MergeDocument::set_region_text`).
    Text,
}

impl MergeDocument {
    /// Replaces a region's text in the result with `text`, as one edit the user can undo, and
    /// counts the region as decided (`RegionChoice::Text`). The user's selections stay on the
    /// text they were on.
    ///
    /// When the region's text ended with a line break and `text` doesn't, one is added, so the
    /// next region's first line doesn't join its last line.
    pub fn set_region_text(&mut self, region_index: usize, text: &str) {
        let (start, end) = self.result_ranges[region_index];
        let replaced = self.result.text().slice(start, end);
        let replacement = with_line_break_of(&replaced, text);
        let replacement_len = replacement.chars().count();

        let changes = ChangeSet::single(Change::new(start, end, replacement));
        let transaction = Transaction {
            selections: self.result.selections().map(&changes),
            changes,
            kind: EditKind::Other,
            auto_closed_offsets: Vec::new(),
        };
        let outcome = self.result.execute(Command::Apply(transaction));
        for changes in &outcome.applied_changes {
            self.map_result_ranges(changes);
        }
        self.result_ranges[region_index] = (start, start + replacement_len);
        self.choices[region_index] = Some(RegionChoice::Text);
        self.choice_count += 1;
    }

    /// How a region's text in the result was decided; `None` while it holds the default (the
    /// change taken, or the base of a conflict).
    pub fn choice(&self, region_index: usize) -> Option<RegionChoice> {
        self.choices[region_index].clone()
    }

    /// Shows `note` above the region in the result ("Suggested by AI", "Needs a test"), until
    /// `clear_region_note`. It follows the region through edits; a click on it is
    /// `MergeResponse::clicked_note`.
    pub fn set_region_note(&mut self, region_index: usize, note: impl Into<String>) {
        self.region_notes[region_index] = Some(note.into());
    }

    pub fn clear_region_note(&mut self, region_index: usize) {
        self.region_notes[region_index] = None;
    }

    pub fn region_note(&self, region_index: usize) -> Option<&str> {
        self.region_notes[region_index].as_deref()
    }

    /// The notes as code lenses of the result, each above its region's first line, with the
    /// index of the region of each.
    pub(super) fn note_lenses(&self) -> (Vec<CodeLens>, Vec<usize>) {
        let text = self.result.text();
        self.region_notes
            .iter()
            .enumerate()
            .filter_map(|(region_index, note)| {
                let line = text.line_of_offset(self.result_ranges[region_index].0);
                Some((CodeLens::new(line, note.as_deref()?), region_index))
            })
            .unzip()
    }
}

/// `text`, ending with `replaced`'s line break if `replaced` ends with one and `text` doesn't.
fn with_line_break_of(replaced: &str, text: &str) -> String {
    let line_break = if replaced.ends_with("\r\n") { "\r\n" } else { "\n" };
    if replaced.ends_with('\n') && !text.is_empty() && !text.ends_with('\n') {
        format!("{text}{line_break}")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use rustext_core::Selections;

    use super::*;

    fn conflict_document() -> MergeDocument {
        MergeDocument::new("a\nx\nb\n", "a\nours\nb\n", "a\ntheirs\nb\n")
    }

    #[test]
    fn set_region_text_replaces_the_region_in_the_result() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];

        document.set_region_text(conflict, "merged\n");

        assert_eq!(document.result_text(), "a\nmerged\nb\n");
    }

    #[test]
    fn set_region_text_decides_the_conflict() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];

        document.set_region_text(conflict, "merged\n");

        assert_eq!(document.unresolved_conflict_count(), 0);
        assert_eq!(document.choice(conflict), Some(RegionChoice::Text));
        assert_eq!(document.resolution(conflict), None);
    }

    #[test]
    fn set_region_text_adds_the_line_break_the_region_had() {
        let mut document = MergeDocument::new("a\r\nx\r\nb\r\n", "a\r\nours\r\nb\r\n", "a\r\ntheirs\r\nb\r\n");
        let conflict = document.conflict_indexes()[0];

        document.set_region_text(conflict, "merged");

        assert_eq!(document.result_text(), "a\r\nmerged\r\nb\r\n");
    }

    #[test]
    fn set_region_text_keeps_the_cursor_on_its_text() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];
        let offset_of_b = document.result_text().find('b').unwrap();
        document.result.execute(Command::SetSelections(Selections::cursor(offset_of_b)));

        document.set_region_text(conflict, "two\nlines\n");

        let head = document.result.selections().primary().head;
        assert_eq!(document.result_text().chars().nth(head), Some('b'));
    }

    #[test]
    fn set_region_text_is_undone_in_one_step() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];

        document.set_region_text(conflict, "merged\n");
        document.result.execute(Command::Undo);

        assert_eq!(document.result_text(), "a\nx\nb\n");
    }

    #[test]
    fn a_later_accept_replaces_the_text_the_host_set() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];

        document.set_region_text(conflict, "one\ntwo\nthree\n");
        document.accept(conflict, Resolution::Theirs);

        assert_eq!(document.result_text(), "a\ntheirs\nb\n");
        assert_eq!(document.choice(conflict), Some(RegionChoice::Resolution(Resolution::Theirs)));
    }

    #[test]
    fn a_note_is_a_lens_above_its_region() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];

        document.set_region_note(conflict, "Suggested by AI");

        let (lenses, regions) = document.note_lenses();
        assert_eq!(lenses, vec![CodeLens::new(1, "Suggested by AI")]);
        assert_eq!(regions, vec![conflict]);
    }

    #[test]
    fn a_note_follows_its_region_when_lines_are_added_above() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];
        document.set_region_note(conflict, "Suggested by AI");

        document.set_region_text(0, "zero\na\n");

        assert_eq!(document.note_lenses().0, vec![CodeLens::new(2, "Suggested by AI")]);
    }

    #[test]
    fn a_cleared_note_is_not_shown() {
        let mut document = conflict_document();
        let conflict = document.conflict_indexes()[0];
        document.set_region_note(conflict, "Suggested by AI");

        document.clear_region_note(conflict);

        assert_eq!(document.region_note(conflict), None);
        assert!(document.note_lenses().0.is_empty());
    }
}
