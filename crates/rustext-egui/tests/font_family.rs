//! `ViewConfig::font_family`: the text and the line numbers are laid out in the host's family.

use egui::epaint::{ClippedShape, Shape};
use egui::{FontFamily, Vec2};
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

fn harness(content: &str, font_family: FontFamily) -> Harness<'static, Fixture> {
    let fixture = Fixture {
        state: EditorState::new(content),
        view: EditorView::default(),
        config: ViewConfig { font_family, cursor_blinking: false, ..ViewConfig::default() },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
    };
    let mut harness = Harness::builder().with_size(Vec2::new(600.0, 300.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            CodeEditor::new(&mut fixture.state, &mut fixture.view, &fixture.config, &fixture.theme, &fixture.keymap)
                .id_salt("editor")
                .show(ui);
        },
        fixture,
    );
    harness.run();
    harness
}

/// The font families of the painted text holding `text`.
fn families_of(harness: &Harness<'_, Fixture>, text: &str) -> Vec<FontFamily> {
    fn collect(shape: &Shape, text: &str, families: &mut Vec<FontFamily>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, text, families)),
            Shape::Text(text_shape) if text_shape.galley.job.text.contains(text) => families
                .extend(text_shape.galley.job.sections.iter().map(|section| section.format.font_id.family.clone())),
            _ => {}
        }
    }

    let mut families = Vec::new();
    for ClippedShape { shape, .. } in &harness.output().shapes {
        collect(shape, text, &mut families);
    }
    families
}

#[test]
fn text_is_monospace_by_default() {
    let harness = harness("hello world", ViewConfig::default().font_family);

    let families = families_of(&harness, "hello world");

    assert!(!families.is_empty());
    assert!(families.iter().all(|family| *family == FontFamily::Monospace));
}

#[test]
fn text_is_laid_out_in_the_configured_font_family() {
    let harness = harness("hello world", FontFamily::Proportional);

    let families = families_of(&harness, "hello world");

    assert!(!families.is_empty());
    assert!(families.iter().all(|family| *family == FontFamily::Proportional));
}

#[test]
fn line_numbers_use_the_configured_font_family() {
    let harness = harness("hello world", FontFamily::Proportional);

    let families = families_of(&harness, "1");

    assert_eq!(families, vec![FontFamily::Proportional]);
}
