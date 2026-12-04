//! A host's Find / Replace buttons: `EditorView::open_find` and `DiffDocument::open_find` open
//! the find widget as Ctrl+F / Ctrl+H do, with the keyboard in the query.

use egui::{Event, Modifiers, PointerButton, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_core::{EditorState, Selection, Selections};
use rustext_egui::{CodeEditor, DiffDocument, DiffEditor, DiffViewConfig, EditorTheme, EditorView, Keymap, ViewConfig};

struct Fixture {
    state: EditorState,
    view: EditorView,
    config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
}

fn harness(content: &str) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        state: EditorState::new(content),
        view: EditorView::default(),
        config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(800.0, 400.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, fixture: &mut Fixture| {
            CodeEditor::new(&mut fixture.state, &mut fixture.view, &fixture.config, &fixture.theme, &fixture.keymap)
                .show(ui);
        },
        fixture,
    );
    harness.run();
    harness
}

fn click_text(harness: &mut Harness<'_, Fixture>, line: usize, column: usize) {
    let pos = harness.state().view.geometry().expect("painted once").cell_left(line, column);
    let modifiers = Modifiers::NONE;
    harness.event(Event::PointerMoved(pos));
    harness.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers });
    harness.step();
    harness.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers });
    harness.run();
}

fn open_find(harness: &mut Harness<'_, Fixture>, shows_replace: bool) {
    let fixture = harness.state_mut();
    fixture.view.open_find(&fixture.state, shows_replace);
    harness.run();
}

fn type_text<State>(harness: &mut Harness<'_, State>, typed: &str) {
    harness.event(Event::Text(typed.to_string()));
    harness.run();
}

#[test]
fn open_find_seeds_the_query_with_the_word_at_the_cursor() {
    let mut harness = harness("alpha beta\nalpha");
    click_text(&mut harness, 0, 1);

    open_find(&mut harness, false);

    let find = &harness.state().view.find;
    assert!(find.is_open);
    assert_eq!(find.query.pattern, "alpha");
    assert_eq!(find.matches().len(), 2);
}

#[test]
fn typing_after_open_find_goes_into_the_query_not_the_text() {
    let mut harness = harness("alpha beta");
    click_text(&mut harness, 0, 7);
    harness.state_mut().state.execute(rustext_core::Command::SetSelections(Selections::single(Selection::new(6, 8))));
    harness.run();

    open_find(&mut harness, false);
    type_text(&mut harness, "x");

    assert_eq!(harness.state().state.text().to_string(), "alpha beta");
    assert!(harness.state().view.find.query.pattern.ends_with('x'));
}

#[test]
fn open_find_focuses_the_query_of_an_editor_without_focus() {
    let mut harness = harness("alpha beta");

    open_find(&mut harness, false);
    type_text(&mut harness, "beta");

    assert_eq!(harness.state().state.text().to_string(), "alpha beta");
    assert!(harness.state().view.find.query.pattern.ends_with("beta"));
}

#[test]
fn open_find_with_replace_shows_the_replace_row() {
    let mut harness = harness("alpha beta");

    open_find(&mut harness, true);

    assert!(harness.state().view.find.is_replace_shown);
    harness.get_by_label("Replace all");
}

#[test]
fn open_find_without_replace_hides_the_replace_row() {
    let mut harness = harness("alpha beta");
    open_find(&mut harness, true);

    open_find(&mut harness, false);

    assert!(!harness.state().view.find.is_replace_shown);
    assert!(harness.query_by_label("Replace all").is_none());
}

#[test]
fn close_find_closes_the_widget() {
    let mut harness = harness("alpha beta");
    open_find(&mut harness, false);

    harness.state_mut().view.close_find();
    harness.run();

    assert!(!harness.state().view.find.is_open);
    assert!(harness.query_by_label("Replace all").is_none());
}

struct DiffFixture {
    document: DiffDocument,
    config: DiffViewConfig,
    view_config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
}

fn diff_harness(old: &str, new: &str) -> Harness<'static, DiffFixture> {
    let fixture = DiffFixture {
        document: DiffDocument::new(old, new),
        config: DiffViewConfig::default(),
        view_config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(1000.0, 500.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, fixture: &mut DiffFixture| {
            DiffEditor::new(
                &mut fixture.document,
                &fixture.config,
                &fixture.view_config,
                &fixture.theme,
                &fixture.keymap,
            )
            .show(ui);
        },
        fixture,
    );
    harness.run();
    harness
}

#[test]
fn diff_open_find_opens_the_new_sides_find_with_the_query_focused() {
    let mut harness = diff_harness("one\ntwo\n", "one\nthree\n");

    harness.state_mut().document.open_find(true);
    harness.run();
    type_text(&mut harness, "three");

    let document = &harness.state().document;
    assert!(document.new_view.find.is_open && document.new_view.find.is_replace_shown);
    assert!(!document.old_view.find.is_open);
    assert!(document.new_view.find.query.pattern.ends_with("three"));
    assert_eq!(document.new.text().to_string(), "one\nthree\n");
}

#[test]
fn diff_close_find_closes_both_sides() {
    let mut harness = diff_harness("one\n", "two\n");
    harness.state_mut().document.open_find(false);
    harness.run();

    harness.state_mut().document.close_find();
    harness.run();

    assert!(!harness.state().document.new_view.find.is_open);
}
