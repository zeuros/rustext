//! Drives the `FindInFiles` panel headlessly.

use std::time::{Duration, Instant};

use egui::Vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_egui::{FindInFiles, FoundMatch};

struct Fixture {
    find: FindInFiles,
    clicked: Vec<FoundMatch>,
}

/// A panel over `a.rs` and `b.rs`, searching `pattern` once the index is built.
fn harness(root: &tempfile::TempDir, pattern: &str) -> Harness<'static, Fixture> {
    std::fs::write(root.path().join("a.rs"), "fn parse() {}\nlet x = parse();\n").unwrap();
    std::fs::write(root.path().join("b.rs"), "// parse here\n").unwrap();
    let mut find = FindInFiles::default();
    find.index(root.path(), vec![root.path().join("a.rs"), root.path().join("b.rs")]);
    find.focus(Some(pattern));
    let mut harness = Harness::builder().with_size(Vec2::new(700.0, 400.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            if let Some(found) = fixture.find.show(ui) {
                fixture.clicked.push(found);
            }
        },
        Fixture { find, clicked: Vec::new() },
    );
    let started = Instant::now();
    while !harness.state().find.has_results() && started.elapsed() < Duration::from_secs(5) {
        harness.run();
    }
    harness
}

#[test]
fn the_matches_are_grouped_under_their_file() {
    let root = tempfile::tempdir().unwrap();

    let harness = harness(&root, "parse");

    assert!(harness.query_by_label("a.rs").is_some());
    assert!(harness.query_by_label("b.rs").is_some());
    assert!(harness.query_by_label_contains("3 matches in 2 files").is_some());
}

#[test]
fn clicking_a_match_gives_its_place() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root, "parse");

    harness.get_by_label_contains("let x = parse").click();
    harness.run();

    let expected = FoundMatch { path: root.path().join("a.rs"), line: 1, start_column: 8, end_column: 13 };
    assert_eq!(harness.state().clicked, [expected]);
}

#[test]
fn stepping_past_the_last_match_wraps_to_the_first() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root, "parse");
    let find = &mut harness.state_mut().find;

    let lines: Vec<usize> = (0..4).filter_map(|_| find.step(false)).map(|found| found.line).collect();

    assert_eq!(lines, [0, 1, 0, 0]);
}

#[test]
fn stepping_backwards_first_goes_to_the_last_match() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root, "parse");

    let found = harness.state_mut().find.step(true).unwrap();

    assert_eq!(found.path, root.path().join("b.rs"));
}
