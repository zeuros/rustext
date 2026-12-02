//! Drives the `GotoAnything` finder headlessly.

use egui::{Event, Key, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_egui::{GotoAnything, GotoEvent};
use rustext_syntax::LanguageRegistry;
use rustext_workspace::{FileTree, SymbolIndex};

struct Fixture {
    finder: GotoAnything,
    tree: FileTree,
    symbols: SymbolIndex,
    events: Vec<GotoEvent>,
}

fn harness(root: &tempfile::TempDir) -> Harness<'static, Fixture> {
    for file in ["src/main.rs", "src/lib.rs", "README.md"] {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    let lib = root.path().join("src/lib.rs");
    std::fs::write(&lib, "\n\npub fn parse_line() {}\n").unwrap();
    let symbols = SymbolIndex::build(&LanguageRegistry::new(), [lib]);
    let mut finder = GotoAnything::default();
    finder.open("");
    let fixture = Fixture { finder, tree: FileTree::scan(root.path()), symbols, events: Vec::new() };
    let mut harness = Harness::builder().with_size(Vec2::new(600.0, 400.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            if let Some(event) = fixture.finder.show(ui, &fixture.tree, &fixture.symbols) {
                fixture.events.push(event);
            }
        },
        fixture,
    );
    harness.run();
    harness
}

fn type_text(harness: &mut Harness<'_, Fixture>, typed: &str) {
    harness.event(Event::Text(typed.to_string()));
    harness.run();
}

#[test]
fn typing_narrows_the_files_listed() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);

    type_text(&mut harness, "main");

    assert!(harness.query_by_label("src/main.rs").is_some());
    assert!(harness.query_by_label("README.md").is_none());
}

#[test]
fn enter_opens_the_best_match_at_the_line_typed() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);
    type_text(&mut harness, "main:3");

    harness.key_press(Key::Enter);
    harness.run();

    let opened = GotoEvent::Open { path: root.path().join("src/main.rs"), line: Some(2) };
    assert_eq!(harness.state().events.last(), Some(&opened));
    assert!(!harness.state().finder.is_open());
}

#[test]
fn moving_down_previews_the_next_file() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);

    harness.key_press(Key::ArrowDown);
    harness.run();

    let previewed = GotoEvent::Preview { path: root.path().join("src/main.rs"), line: None };
    assert_eq!(harness.state().events.last(), Some(&previewed));
}

#[test]
fn escape_cancels_and_closes_the_finder() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);

    harness.key_press(Key::Escape);
    harness.run();

    assert_eq!(harness.state().events.last(), Some(&GotoEvent::Cancel));
    assert!(!harness.state().finder.is_open());
}

#[test]
fn an_at_sign_lists_the_definitions_and_opens_at_the_one_chosen() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);
    type_text(&mut harness, "@parse");

    harness.key_press(Key::Enter);
    harness.run();

    let opened = GotoEvent::Open { path: root.path().join("src/lib.rs"), line: Some(2) };
    assert_eq!(harness.state().events.last(), Some(&opened));
}
