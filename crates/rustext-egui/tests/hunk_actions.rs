//! Hunk headers (D44): the host's actions in a row above each hunk; a click comes back with the
//! hunk and its line ranges.

use egui::{Event, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use rustext_diff::LineRange;
use rustext_egui::{
    DiffDocument, DiffEditor, DiffViewConfig, DiffViewMode, EditorTheme, HunkAction, Keymap, ViewConfig,
};

const ACTIONS: &[&str] = &["Stage hunk", "Discard"];

struct Fixture {
    document: DiffDocument,
    config: DiffViewConfig,
    view_config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
    clicked: Vec<HunkAction>,
}

fn harness(old: &str, new: &str, mode: DiffViewMode) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        document: DiffDocument::new(old, new),
        config: DiffViewConfig { mode, inline_below_width: 0.0, ..DiffViewConfig::default() },
        view_config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
        clicked: Vec::new(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(1000.0, 400.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            let response = DiffEditor::new(
                &mut fixture.document,
                &fixture.config,
                &fixture.view_config,
                &fixture.theme,
                &fixture.keymap,
            )
            .hunk_actions(ACTIONS)
            .show(ui);
            fixture.clicked.extend(response.hunk_action);
        },
        fixture,
    );
    harness.run();
    harness
}

fn click_at(harness: &mut Harness<'_, Fixture>, pos: Pos2) {
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }
}

/// The center of the char at `column` of a lens row of the new side (lenses use a font 0.85
/// times the code's size).
fn lens_char(harness: &Harness<'_, Fixture>, row: usize, column: usize) -> Pos2 {
    let geometry = harness.state().document.new_view.geometry().unwrap();
    let row_start = geometry.cell_center(row, 0);
    let lens_char_width = geometry.char_width * 0.85;
    Pos2::new(row_start.x - geometry.char_width / 2.0 + (column as f32 + 0.5) * lens_char_width, row_start.y)
}

#[test]
fn clicking_a_hunk_action_reports_the_hunk_and_its_lines() {
    let mut harness = harness("a\nb\nc\nd\n", "a\nB\nc\nD\nE\n", DiffViewMode::SideBySide);

    // New side rows: a, header, B, c, header, D, E.
    let discard = lens_char(&harness, 4, "Stage hunk | ".len() + 2);
    click_at(&mut harness, discard);

    let expected = HunkAction { action_index: 1, hunk_index: 1, old: LineRange::new(3, 4), new: LineRange::new(3, 5) };
    assert_eq!(harness.state().clicked, vec![expected]);
}

#[test]
fn a_deleted_hunk_has_its_header_in_an_inline_view() {
    let mut harness = harness("a\nb\nc\n", "a\nc\n", DiffViewMode::Inline);

    // Rows: a, header, the removed b, c.
    let stage = lens_char(&harness, 1, 2);
    click_at(&mut harness, stage);

    let expected = HunkAction { action_index: 0, hunk_index: 0, old: LineRange::new(1, 2), new: LineRange::new(1, 1) };
    assert_eq!(harness.state().clicked, vec![expected]);
}

#[test]
fn a_click_on_the_line_below_a_header_is_no_action() {
    let mut harness = harness("a\nb\n", "a\nB\n", DiffViewMode::SideBySide);

    let line_b = harness.state().document.new_view.geometry().unwrap().cell_center(2, 0);
    click_at(&mut harness, line_b);

    assert!(harness.state().clicked.is_empty());
    let new = &harness.state().document.new;
    assert_eq!(new.text().position(new.selections().primary().head).line, 1);
}
