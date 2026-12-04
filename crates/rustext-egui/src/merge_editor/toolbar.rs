//! The merge editor's toolbar: where the current conflict is, moving between conflicts, and the
//! resolutions to accept.

use egui::Ui;
use rustext_diff::merge::Resolution;

use super::MergeDocument;

pub(super) fn show_toolbar(ui: &mut Ui, document: &mut MergeDocument) {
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
