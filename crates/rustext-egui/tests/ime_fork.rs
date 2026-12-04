//! The IME descriptor built for storytold's egui fork (`storytold-egui` feature), run by
//! `scripts/check_egui_fork.sh`.
#![cfg(feature = "storytold-egui")]

use egui::output::IMEOutput;
use egui::{Event, Modifiers, PointerButton, Vec2};
use egui_kittest::Harness;
use rustext_core::EditorState;
use rustext_egui::{CodeEditor, EditorTheme, EditorView, Keymap, ViewConfig};

struct Fixture {
    state: EditorState,
    view: EditorView,
    config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
}

fn focused_editor(content: &str) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        state: EditorState::new(content),
        view: EditorView::default(),
        config: ViewConfig { cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(800.0, 400.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            CodeEditor::new(&mut fixture.state, &mut fixture.view, &fixture.config, &fixture.theme, &fixture.keymap)
                .show(ui);
        },
        fixture,
    );
    harness.run();

    let pos = harness.state().view.geometry().expect("painted once").cell_left(0, 0);
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.step();
    harness
}

fn ime(harness: &Harness<'_, Fixture>) -> IMEOutput {
    harness.output().platform_output.ime.clone().expect("a focused editor sends its IME descriptor")
}

#[test]
fn typing_keeps_the_ime_context_generation() {
    let mut harness = focused_editor("héllo\nworld\n");
    let before = ime(&harness);

    harness.event(Event::Text("x".into()));
    harness.step();
    let after = ime(&harness);

    assert_ne!(before.context_generation, 0);
    assert_eq!(after.context_generation, before.context_generation);
    assert_eq!(after.owner, before.owner);
}

#[test]
fn surrounding_text_is_the_cursor_line_with_byte_offsets() {
    let mut harness = focused_editor("héllo\nworld\n");
    harness.event(Event::Text("x".into()));
    harness.step();

    let ime = ime(&harness);
    let surrounding = ime.surrounding_text.available().expect("the editor provides its line");

    assert_eq!(surrounding.text, "xhéllo");
    assert_eq!(surrounding.cursor, 1);
}
