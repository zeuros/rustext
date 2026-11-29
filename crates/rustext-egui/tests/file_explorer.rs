//! Drives the `FileExplorer` sidebar headlessly.

use std::path::PathBuf;

use egui::Vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rustext_egui::FileExplorer;

struct Fixture {
    explorer: FileExplorer,
    clicked: Option<PathBuf>,
}

fn harness(root: &tempfile::TempDir) -> Harness<'static, Fixture> {
    std::fs::create_dir_all(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/main.rs"), "").unwrap();
    std::fs::write(root.path().join("README.md"), "").unwrap();
    let fixture = Fixture { explorer: FileExplorer::new(root.path()), clicked: None };
    let mut harness = Harness::builder().with_size(Vec2::new(300.0, 300.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            if let Some(path) = fixture.explorer.show(ui, None) {
                fixture.clicked = Some(path);
            }
        },
        fixture,
    );
    harness.run();
    harness
}

#[test]
fn clicking_a_closed_folder_shows_its_files() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);
    assert!(harness.query_by_label("main.rs").is_none());

    harness.get_by_label("src").click();
    harness.run();

    assert!(harness.query_by_label("main.rs").is_some());
}

#[test]
fn clicking_a_file_returns_its_path() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);

    harness.get_by_label("README.md").click();
    harness.run();

    assert_eq!(harness.state().clicked, Some(root.path().join("README.md")));
}

#[test]
fn revealing_a_file_opens_its_folders() {
    let root = tempfile::tempdir().unwrap();
    let mut harness = harness(&root);

    harness.state_mut().explorer.reveal(&root.path().join("src/main.rs"));
    harness.run();

    assert!(harness.query_by_label("main.rs").is_some());
}
