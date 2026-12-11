//! Drives the `MergeEditor` headlessly through its toolbar.

use egui::{Event, Modifiers, PointerButton, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_egui::{EditorTheme, Keymap, MergeDocument, MergeEditor, ViewConfig};

const WIDTH: f32 = 1100.0;

struct Fixture {
    document: MergeDocument,
    view_config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
    clicked_notes: Vec<usize>,
}

fn harness(base: &str, ours: &str, theirs: &str) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        document: MergeDocument::new(base, ours, theirs),
        view_config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
        clicked_notes: Vec::new(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(WIDTH, 600.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, fixture: &mut Fixture| {
            let response =
                MergeEditor::new(&mut fixture.document, &fixture.view_config, &fixture.theme, &fixture.keymap).show(ui);
            fixture.clicked_notes.extend(response.clicked_note);
        },
        fixture,
    );
    harness.run();
    harness
}

#[test]
fn toolbar_buttons_resolve_conflicts() {
    let mut harness = harness("a\nx\nb\ny\n", "a\nX1\nb\nY1\n", "a\nX2\nb\nY2\n");
    assert_eq!(harness.state().document.unresolved_conflict_count(), 2);

    harness.get_by_label("Accept theirs").click();
    harness.run();
    assert_eq!(harness.state().document.result_text(), "a\nX2\nb\ny\n");

    harness.get_by_label("Next").click();
    harness.run();
    harness.get_by_label("Ours then theirs").click();
    harness.run();
    assert_eq!(harness.state().document.result_text(), "a\nX2\nb\nY1\nY2\n");
    assert_eq!(harness.state().document.unresolved_conflict_count(), 0);

    harness.get_by_label("All ours").click();
    harness.run();
    assert_eq!(harness.state().document.result_text(), "a\nX1\nb\nY1\n");
}

#[test]
fn the_result_scrolls_with_the_inputs_and_settles() {
    // 60 unchanged lines, then a conflict: the inputs and the result have the same lines up to it.
    let base: String = (0..60).map(|line| format!("line {line}\n")).collect::<String>() + "x\n";
    let ours = base.replace("x\n", "ours\n");
    let theirs = base.replace("x\n", "theirs\n");
    let mut harness = harness(&base, &ours, &theirs);
    let row_height = harness.state().document.result_view.geometry().unwrap().row_height;

    harness.state_mut().document.ours_view.scroll_offset.y = 20.0 * row_height;
    harness.run();

    let result_scroll = harness.state().document.result_view.scroll_offset.y;
    assert!((result_scroll - 20.0 * row_height).abs() < 1.0, "result scrolled to {result_scroll}");

    harness.state_mut().document.result_view.scroll_offset.y = 30.0 * row_height;
    harness.run();
    let inputs_scroll = harness.state().document.theirs_view.scroll_offset.y;
    assert!((inputs_scroll - 30.0 * row_height).abs() < 1.0, "inputs scrolled to {inputs_scroll}");
}

#[test]
fn clicking_a_note_reports_its_region() {
    let mut harness = harness("a\nx\nb\n", "a\nours\nb\n", "a\ntheirs\nb\n");
    let conflict = harness.state().document.conflict_indexes()[0];
    harness.state_mut().document.set_region_text(conflict, "merged\n");
    harness.state_mut().document.set_region_note(conflict, "Suggested by AI");
    harness.run();

    // Result rows: line 0, the note above line 1, line 1.
    let note = harness.state().document.result_view.geometry().unwrap().cell_center(1, 2);
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: note,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }

    assert_eq!(harness.state().clicked_notes, vec![conflict]);
}

#[test]
fn clicking_a_conflict_lines_check_box_picks_it() {
    let mut harness = harness("a\nx\nb\n", "a\no1\no2\nb\n", "a\nt1\nb\n");
    let geometry = harness.state().document.theirs_view.geometry().unwrap();
    // Theirs starts right of the middle; its glyph margin is one row wide.
    let check_box =
        egui::pos2(WIDTH / 2.0 + 1.0 + geometry.row_height / 2.0, geometry.row_top(1) + geometry.row_height / 2.0);

    click_at(&mut harness, check_box);
    assert_eq!(harness.state().document.result_text(), "a\nt1\nb\n");

    click_at(&mut harness, check_box);
    assert_eq!(harness.state().document.result_text(), "a\nb\n");
}

fn click_at(harness: &mut Harness<'static, Fixture>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run();
}

#[test]
fn a_file_with_conflict_markers_opens_with_its_conflicts_unresolved() {
    let marked = rustext_diff::parse_conflict_markers(
        "a\n<<<<<<< HEAD\nours\n||||||| base\nx\n=======\ntheirs\n>>>>>>> feature\nb\n",
        rustext_diff::DEFAULT_CONFLICT_MARKER_SIZE,
    )
    .unwrap();

    let mut document = MergeDocument::with_regions(marked.input, marked.regions);

    assert_eq!(document.unresolved_conflict_count(), 1);
    assert_eq!(document.result_text(), "a\nx\nb\n");
    document.accept_all(rustext_diff::merge::Resolution::Theirs);
    assert_eq!(document.result_text(), "a\ntheirs\nb\n");
}

#[test]
fn the_minimap_shows_on_theirs_not_on_ours_scrolled_with_it() {
    let mut harness = harness("a\nx\n", "a\nX1\n", "a\nX2\n");
    let text_widths = |harness: &Harness<'static, Fixture>| {
        let document = &harness.state().document;
        let width = |view: &rustext_egui::EditorView| view.geometry().unwrap().text_rect.width();
        (width(&document.ours_view), width(&document.theirs_view))
    };
    let (ours_without, theirs_without) = text_widths(&harness);

    harness.state_mut().view_config.minimap = true;
    harness.run();
    let (ours, theirs) = text_widths(&harness);

    assert_eq!(ours, ours_without);
    assert!(theirs < theirs_without);
}
