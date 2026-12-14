//! Drives the `DiffEditor` headlessly: selecting lines for a patch, navigating changes,
//! expanding collapsed regions, editing the new side.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_diff::{
    CollapseOptions, DiffOptions, GitHunkPick, Hunk, LineDiff, LineRange, LineSelection, PatchDirection, build_patch,
    git_hunk_picks, unified_diff,
};
use rustext_egui::diff_editor::select_lines;
use rustext_egui::{DiffDocument, DiffEditor, DiffSide, DiffViewConfig, DiffViewMode, EditorTheme, Keymap, ViewConfig};

struct Fixture {
    document: DiffDocument,
    /// `DiffResponse::diff_changed` of the last frame.
    diff_changed: bool,
    config: DiffViewConfig,
    view_config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
}

fn harness(old: &str, new: &str, config: DiffViewConfig) -> Harness<'static, Fixture> {
    harness_of(DiffDocument::new(old, new), config)
}

fn harness_of(document: DiffDocument, config: DiffViewConfig) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        document,
        diff_changed: false,
        config,
        view_config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(1000.0, 500.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, fixture: &mut Fixture| {
            fixture.diff_changed = DiffEditor::new(
                &mut fixture.document,
                &fixture.config,
                &fixture.view_config,
                &fixture.theme,
                &fixture.keymap,
            )
            .show(ui)
            .diff_changed;
        },
        fixture,
    );
    harness.run();
    harness
}

#[test]
fn wrapped_lines_stay_aligned_with_the_other_side() {
    let config =
        DiffViewConfig { mode: DiffViewMode::SideBySide, inline_below_width: 0.0, ..DiffViewConfig::default() };
    let mut harness = harness("aaaa bbbb cccc dddd\nsame\n", "short\nsame\n", config);
    harness.state_mut().view_config.word_wrap = rustext_egui::code_editor::WordWrap::Column(10);
    harness.run();

    // The old line wraps into rows 0..=1: the new side pads row 1, so `same` is on row 2 on both.
    let new_same = harness.state().document.new_view.geometry().unwrap().cell_center(2, 1);
    click(&mut harness, new_same);
    let new = &harness.state().document.new;
    assert_eq!(new.text().position(new.selections().primary().head).line, 1);

    let old_continuation = harness.state().document.old_view.geometry().unwrap().cell_center(1, 1);
    click(&mut harness, old_continuation);
    let old = &harness.state().document.old;
    assert_eq!(old.text().position(old.selections().primary().head).line, 0);
}

#[test]
fn the_accessible_viewer_reads_the_change_at_the_cursor() {
    use egui_kittest::kittest::Queryable;
    let config =
        DiffViewConfig { mode: DiffViewMode::SideBySide, inline_below_width: 0.0, ..DiffViewConfig::default() };
    let mut harness = harness("a\nb\nc\n", "a\nB\nc\n", config);
    let first_line = harness.state().document.new_view.geometry().unwrap().cell_center(0, 0);
    click(&mut harness, first_line);

    harness.key_press(Key::F7);
    harness.key_press_modifiers(Modifiers::ALT, Key::F2);
    harness.run();
    assert!(harness.state().document.shows_accessible_viewer);
    harness.get_by_label("Change 1 of 1");
    harness.get_by_label("removed line 2: b");
    harness.get_by_label("added line 2: B");

    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().document.shows_accessible_viewer);
}

fn click(harness: &mut Harness<'_, Fixture>, pos: Pos2) {
    harness.event(Event::PointerMoved(pos));
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

fn click_new_row(harness: &mut Harness<'_, Fixture>, row: usize) {
    let pos = harness.state().document.new_view.geometry().expect("painted").cell_center(row, 2);
    click(harness, pos);
}

#[test]
fn clicking_an_added_line_selects_it_for_staging() {
    let mut harness =
        harness("a\nb\n", "a\nx\nb\n", DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });

    click_new_row(&mut harness, 1);

    let document = &harness.state().document;
    assert_eq!(document.focused_side(), DiffSide::New);
    let selection = document.selected_lines();
    assert_eq!(selection, LineSelection { new_lines: [1].into(), ..LineSelection::default() });
    let patch =
        build_patch(document.diff(), document.old.text(), document.new.text(), &selection, PatchDirection::Stage, "f");
    assert_eq!(patch.unwrap(), "--- a/f\n+++ b/f\n@@ -1,0 +2 @@\n+x\n");
}

#[test]
fn f7_goes_to_the_next_change() {
    let old: String = (0..30).map(|line| format!("line {line}\n")).collect();
    let new = old.replace("line 5\n", "five\n").replace("line 20\n", "twenty\n");
    let mut harness = harness(&old, &new, DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });
    click_new_row(&mut harness, 0);

    harness.key_press(Key::F7);
    harness.run();
    let line_of_cursor = |harness: &Harness<'_, Fixture>| {
        let new = &harness.state().document.new;
        new.text().line_of_offset(new.selections().primary().head)
    };
    assert_eq!(line_of_cursor(&harness), 5);

    harness.key_press(Key::F7);
    harness.run();
    assert_eq!(line_of_cursor(&harness), 20);

    harness.key_press_modifiers(Modifiers::SHIFT, Key::F7);
    harness.run();
    assert_eq!(line_of_cursor(&harness), 5);
}

#[test]
fn going_to_a_change_off_screen_centers_it() {
    let old: String = (0..200).map(|line| format!("line {line}\n")).collect();
    let new = old.replace("line 100\n", "hundred\n");
    let mut document = DiffDocument::new(&old, &new);
    document.go_to_change(true);
    let harness = harness_of(document, DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });
    let geometry = harness.state().document.new_view.geometry().expect("drawn");
    let change_center = geometry.row_top(100) + geometry.row_height / 2.0;
    let viewport_center = geometry.text_rect.center().y;
    assert!(
        (change_center - viewport_center).abs() <= geometry.row_height,
        "the change is at {change_center}, the viewport's center at {viewport_center}"
    );
}

#[test]
fn clicking_a_collapsed_region_expands_it() {
    let old: String = (0..30).map(|line| format!("line {line}\n")).collect();
    let new = old.replace("line 20\n", "twenty\n");
    let config = DiffViewConfig {
        collapse_unchanged: Some(CollapseOptions::default()),
        inline_below_width: 0.0,
        ..DiffViewConfig::default()
    };
    let mut harness = harness(&old, &new, config);

    click_new_row(&mut harness, 0);

    // The first 17 unchanged lines were one collapsed row: now every line has its own row.
    click_new_row(&mut harness, 3);
    let new = &harness.state().document.new;
    assert_eq!(new.text().line_of_offset(new.selections().primary().head), 3);
}

#[test]
fn typing_in_the_new_side_recomputes_the_diff() {
    let mut harness =
        harness("a\nb\n", "a\nb\n", DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });
    assert!(harness.state().document.diff().is_identical());

    click_new_row(&mut harness, 1);
    harness.event(Event::Text("!".into()));
    harness.run();

    assert_eq!(harness.state().document.diff().hunks.len(), 1);
}

#[test]
fn inline_view_lets_removed_lines_be_selected() {
    let config = DiffViewConfig { mode: DiffViewMode::Inline, ..DiffViewConfig::default() };
    let mut harness = harness("a\nold\nb\n", "a\nnew\nb\n", config);

    // Row 1 shows the removed line "old" (a foreign row), row 2 the added "new".
    click_new_row(&mut harness, 1);

    let selection = harness.state().document.selected_lines();
    assert!(selection.old_lines.contains(&1));
}

#[test]
fn old_side_is_read_only_by_default() {
    let mut harness = harness("a\n", "a\n", DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });
    let pos = harness.state().document.old_view.geometry().expect("painted").cell_center(0, 0);
    click(&mut harness, pos);

    harness.event(Event::Text("x".into()));
    harness.run();

    assert_eq!(harness.state().document.old.text().to_string(), "a\n");
}

#[test]
fn lines_clicked_in_a_git_diff_are_numbered_in_its_hunk() {
    let (old, new) = ("a\nb\nc\nd\n", "a\nB\nc\nD\n");
    let patch = "@@ -1,4 +1,4 @@\n a\n-b\n+B\n c\n-d\n+D\n";
    let diff = unified_diff(patch, &old.into(), &new.into(), &DiffOptions::default()).unwrap();
    let config = DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() };
    let mut harness = harness_of(DiffDocument::with_diff(old, new, diff), config);

    click_new_row(&mut harness, 3);

    let picks = git_hunk_picks(patch, &harness.state().document.selected_lines());
    assert_eq!(picks, Ok(vec![GitHunkPick { hunk_index: 0, body_lines: vec![5] }]));
}

#[test]
fn programmatic_line_selection() {
    let mut harness =
        harness("a\nb\nc\n", "a\nB\nC\n", DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });

    select_lines(&mut harness.state_mut().document.new, 1, 2);

    assert_eq!(harness.state().document.selected_lines().new_lines, [1, 2].into());
}

#[test]
fn dragging_the_separator_resizes_the_sides() {
    let mut harness = harness("a\n", "b\n", DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() });
    let middle = Pos2::new(500.0, 250.0);
    let target = Pos2::new(300.0, 250.0);

    harness.event(Event::PointerMoved(middle));
    harness.event(Event::PointerButton {
        pos: middle,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.event(Event::PointerMoved(target));
    harness.step();
    harness.event(Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();

    let ratio = harness.state().document.dragged_split_ratio.expect("dragged");
    assert!((ratio - 0.3).abs() < 0.02, "ratio {ratio}");
}

#[test]
fn clicking_a_moved_blocks_lens_goes_to_where_it_moved() {
    let main = "fn main() {\n    println!(\"hello\");\n}\n";
    let helper = "fn helper() -> u32 {\n    let answer = 42;\n    answer\n}\n";
    let diff_options = rustext_diff::DiffOptions { detect_moves: true, ..rustext_diff::DiffOptions::default() };
    let config = DiffViewConfig {
        mode: DiffViewMode::SideBySide,
        inline_below_width: 0.0,
        diff_options,
        ..DiffViewConfig::default()
    };
    let mut harness = harness(&format!("{main}\n{helper}"), &format!("{helper}\n{main}"), config);
    assert_eq!(harness.state().document.diff().moves.len(), 1);

    // Row 0 of the old side is the lens above the moved `main`.
    let old_lens = harness.state().document.old_view.geometry().unwrap().cell_center(0, 2);
    click(&mut harness, old_lens);

    let document = &harness.state().document;
    assert_eq!(document.focused_side(), DiffSide::New);
    assert_eq!(document.new.text().position(document.new.selections().primary().head).line, 5);
}

#[test]
fn folding_a_block_of_the_new_side_hides_its_rows_on_both_sides() {
    let config =
        DiffViewConfig { mode: DiffViewMode::SideBySide, inline_below_width: 0.0, ..DiffViewConfig::default() };
    let mut harness = harness("fn f() {\n    a;\n    b;\n}\nend\n", "fn f() {\n    a;\n    c;\n}\nend\n", config);
    click_new_row(&mut harness, 0);

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::OpenBracket);
    harness.run();

    assert_eq!(harness.state().document.new_view.folds.folded_header_lines(), vec![0]);
    // The removed `b;` beside the folded lines is hidden too: `}` is row 1 on both sides.
    click_new_row(&mut harness, 1);
    let new = &harness.state().document.new;
    assert_eq!(new.text().position(new.selections().primary().head).line, 3);
    let old_row_1 = harness.state().document.old_view.geometry().unwrap().cell_center(1, 0);
    click(&mut harness, old_row_1);
    let old = &harness.state().document.old;
    assert_eq!(old.text().position(old.selections().primary().head).line, 3);
}

/// Git's hunk for "a b c" to "a x c" when it takes `a` as changed too: rustext alone would
/// find `b` to `x` only.
fn host_diff() -> LineDiff {
    let hunk = Hunk { old: LineRange::new(0, 2), new: LineRange::new(0, 2), inner_changes: Vec::new() };
    LineDiff { hunks: vec![hunk], old_line_count: 3, new_line_count: 3, ..LineDiff::default() }
}

fn side_by_side() -> DiffViewConfig {
    DiffViewConfig { inline_below_width: 0.0, ..DiffViewConfig::default() }
}

#[test]
fn a_host_diff_is_shown_instead_of_a_computed_one() {
    let harness = harness_of(DiffDocument::with_diff("a\nb\nc\n", "a\nx\nc\n", host_diff()), side_by_side());

    let document = &harness.state().document;
    assert!(document.is_diff_from_host());
    assert_eq!(*document.diff(), host_diff());
}

#[test]
fn an_edit_keeps_the_host_diff_until_the_host_sets_the_next() {
    let mut harness = harness_of(DiffDocument::with_diff("a\nb\nc\n", "a\nx\nc\n", host_diff()), side_by_side());

    click_new_row(&mut harness, 2);
    harness.event(Event::Text("!".into()));
    harness.run();

    assert_eq!(*harness.state().document.diff(), host_diff());
    assert!(!harness.state().diff_changed);
}

#[test]
fn a_host_diff_longer_than_the_edited_text_is_still_drawn() {
    let mut harness = harness_of(DiffDocument::with_diff("a\nb\nc\n", "a\nx\nc\n", host_diff()), side_by_side());

    click_new_row(&mut harness, 0);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.key_press(Key::Backspace);
    harness.run();

    assert_eq!(harness.state().document.new.text().to_string(), "");
    assert_eq!(*harness.state().document.diff(), host_diff());
}

#[test]
fn new_texts_are_diffed_by_rustext_again() {
    let mut document = DiffDocument::with_diff("a\nb\nc\n", "a\nx\nc\n", host_diff());

    document.set_texts("a\n".into(), "a\nb\n".into());
    let mut harness = harness_of(document, side_by_side());
    harness.run();

    let document = &harness.state().document;
    assert!(!document.is_diff_from_host());
    assert_eq!(document.diff().hunks.len(), 1);
    assert_eq!(document.diff().hunks[0].new, LineRange::new(1, 2));
}

#[test]
fn a_host_diff_beyond_the_texts_is_drawn_in_every_view() {
    for mode in [DiffViewMode::SideBySide, DiffViewMode::Inline] {
        let config = DiffViewConfig {
            mode,
            inline_below_width: 0.0,
            collapse_unchanged: Some(CollapseOptions::default()),
            ..DiffViewConfig::default()
        };
        let mut harness = harness_of(DiffDocument::with_diff("", "", host_diff()), config);
        harness.run();
        harness.key_press(Key::F7);
        harness.key_press_modifiers(Modifiers::ALT, Key::F2);
        harness.run();
    }
}

const LINE_ENDING_NOTICE: &str = "Line endings differ: CRLF → LF (2 lines not marked as changed)";

#[test]
fn ignored_line_endings_are_named_once_above_the_diff() {
    let diff_options = DiffOptions { ignore_line_endings: true, ..DiffOptions::default() };
    let config = DiffViewConfig { diff_options, ..side_by_side() };

    let harness = harness("a\r\nb\r\nc\r\n", "a\nB\nc\n", config);

    assert!(harness.query_by_label(LINE_ENDING_NOTICE).is_some());
    assert_eq!(harness.state().document.diff().hunks.len(), 1);
}

#[test]
fn no_line_ending_notice_when_line_endings_are_changes() {
    let harness = harness("a\r\nb\r\nc\r\n", "a\nB\nc\n", side_by_side());

    assert!(harness.query_by_label(LINE_ENDING_NOTICE).is_none());
    assert_eq!(harness.state().document.diff().hunks[0].new, LineRange::new(0, 3));
}

#[test]
fn a_host_diff_ignoring_line_endings_gets_the_notice() {
    let hunk = Hunk { old: LineRange::new(1, 2), new: LineRange::new(1, 2), inner_changes: Vec::new() };
    let diff = LineDiff { hunks: vec![hunk], old_line_count: 3, new_line_count: 3, ..LineDiff::default() };

    let harness = harness_of(DiffDocument::with_diff("a\r\nb\r\nc\r\n", "a\nB\nc\n", diff), side_by_side());

    assert!(harness.query_by_label(LINE_ENDING_NOTICE).is_some());
}

#[test]
fn both_sides_scroll_right_to_the_end_of_the_longer_side() {
    let config =
        DiffViewConfig { mode: DiffViewMode::SideBySide, inline_below_width: 0.0, ..DiffViewConfig::default() };
    let long_line = "x".repeat(300);
    let mut harness = harness("short\n", &format!("{long_line}\n"), config);

    harness.state_mut().document.new_view.scroll_offset.x = 10_000.0;
    harness.run();

    let old_scroll_x = harness.state().document.old_view.scroll_offset.x;
    let new_scroll_x = harness.state().document.new_view.scroll_offset.x;
    assert!(new_scroll_x > 1000.0, "new side scrolled to {new_scroll_x}");
    assert_eq!(old_scroll_x, new_scroll_x);
}

/// Right edges of the old and new sides' text.
fn text_rights(harness: &Harness<'static, Fixture>) -> (f32, f32) {
    let document = &harness.state().document;
    (document.old_view.geometry().unwrap().text_rect.right(), document.new_view.geometry().unwrap().text_rect.right())
}

#[test]
fn side_by_side_shows_the_minimap_on_the_new_side_only() {
    let mut harness = harness("a\nb\n", "a\nB\n", DiffViewConfig::default());
    let (old_right_without, new_right_without) = text_rights(&harness);

    harness.state_mut().view_config.minimap = true;
    harness.run();
    let (old_right, new_right) = text_rights(&harness);

    assert_eq!(old_right, old_right_without);
    assert!(new_right < new_right_without);
}

#[test]
fn the_inline_minimap_shows_removed_lines_in_their_color() {
    let config = DiffViewConfig { mode: DiffViewMode::Inline, collapse_unchanged: None, ..DiffViewConfig::default() };
    let mut harness = harness("a\nold\nc\n", "a\nnew\nc\n", config);
    harness.state_mut().view_config.minimap = true;
    harness.state_mut().view_config.overview_ruler = false;
    harness.run();
    let text_right = harness.state().document.new_view.geometry().unwrap().text_rect.right();
    let removed_rgb = &harness.state().theme.removed_line_background.to_srgba_unmultiplied()[..3];

    let has_removed_row = harness.output().shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(rect) => {
            rect.rect.left() >= text_right && &rect.fill.to_srgba_unmultiplied()[..3] == removed_rgb
        }
        _ => false,
    });

    assert!(has_removed_row);
}
