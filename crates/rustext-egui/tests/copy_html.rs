//! Copy as coloured HTML: with `copy_with_syntax_highlighting` the editor hands the host the
//! copied text and its HTML instead of writing egui's clipboard.

use egui::{Event, OutputCommand, Vec2};
use egui_kittest::Harness;
use rustext_core::style::{LineStyler, Rgba, StyledSpan, TextStyle};
use rustext_core::{Command, EditorState, Selection, Selections, Text};
use rustext_egui::{CodeEditor, EditorTheme, EditorView, Keymap, ViewConfig};

/// Colors every line's first char red.
struct FirstCharStyler;

impl LineStyler for FirstCharStyler {
    fn style_line(&mut self, _text: &Text, _line: usize) -> Vec<StyledSpan> {
        let style = TextStyle { foreground: Some(Rgba::hex(0xff0000)), ..TextStyle::default() };
        vec![StyledSpan { start_column: 0, end_column: 1, style }]
    }

    fn invalidate_from(&mut self, _first_changed_line: usize) {}
}

struct Fixture {
    state: EditorState,
    view: EditorView,
    config: ViewConfig,
    theme: EditorTheme,
    keymap: Keymap,
    copied_text: Option<String>,
    copied_html: Option<String>,
}

fn harness(content: &str, config: ViewConfig) -> Harness<'static, Fixture> {
    let mut state = EditorState::new(content);
    state.execute(Command::SetSelections(Selections::single(Selection::new(0, 3))));
    let fixture = Fixture {
        state,
        view: EditorView::default(),
        config: ViewConfig { cursor_blinking: false, ..config },
        theme: EditorTheme::dark(),
        keymap: Keymap::vscode(),
        copied_text: None,
        copied_html: None,
    };
    let mut harness = Harness::builder().with_size(Vec2::new(600.0, 300.0)).build_ui_state(
        |ui, fixture: &mut Fixture| {
            let mut styler = FirstCharStyler;
            let response = CodeEditor::new(
                &mut fixture.state,
                &mut fixture.view,
                &fixture.config,
                &fixture.theme,
                &fixture.keymap,
            )
            .styler(&mut styler)
            .id_salt("editor")
            .show(ui);
            response.response.request_focus();
            if response.outcome.clipboard.is_some() {
                fixture.copied_text = response.outcome.clipboard.map(|clipboard| clipboard.text);
                fixture.copied_html = response.copied_html;
            }
        },
        fixture,
    );
    harness.run();
    harness
}

fn host_copy() -> ViewConfig {
    ViewConfig { copy_with_syntax_highlighting: true, ..ViewConfig::default() }
}

fn send(harness: &mut Harness<'_, Fixture>, event: Event) -> Vec<OutputCommand> {
    harness.event(event);
    harness.step();
    let commands = harness.output().platform_output.commands.clone();
    harness.run();
    commands
}

fn wrote_egui_clipboard(commands: &[OutputCommand]) -> bool {
    commands.iter().any(|command| matches!(command, OutputCommand::CopyText(_)))
}

#[test]
fn a_copy_gives_the_host_the_text_and_its_coloured_html() {
    let mut harness = harness("abcdef", host_copy());

    let commands = send(&mut harness, Event::Copy);

    let fixture = harness.state();
    assert_eq!(fixture.copied_text.as_deref(), Some("abc"));
    let html = fixture.copied_html.as_deref().expect("html");
    assert!(html.contains("<div><span style=\"color: #ff0000;\">a</span>bc</div>"), "{html}");
    assert!(!wrote_egui_clipboard(&commands));
}

#[test]
fn a_cut_gives_the_html_of_the_text_it_deleted() {
    let mut harness = harness("abcdef", host_copy());

    send(&mut harness, Event::Cut);

    let fixture = harness.state();
    assert_eq!(fixture.state.text().to_string(), "def");
    assert!(fixture.copied_html.as_deref().expect("html").contains(">a</span>bc</div>"));
}

#[test]
fn a_copy_longer_than_the_limit_gets_no_html_but_still_its_text() {
    let config = ViewConfig { copy_html_max_chars: 2, ..host_copy() };
    let mut harness = harness("abcdef", config);

    let commands = send(&mut harness, Event::Copy);

    assert_eq!(harness.state().copied_text.as_deref(), Some("abc"));
    assert_eq!(harness.state().copied_html, None);
    assert!(!wrote_egui_clipboard(&commands));
}

#[test]
fn without_the_option_the_editor_writes_egui_clipboard_and_no_html() {
    let mut harness = harness("abcdef", ViewConfig::default());

    let commands = send(&mut harness, Event::Copy);

    assert!(commands.contains(&OutputCommand::CopyText("abc".to_string())));
    assert_eq!(harness.state().copied_html, None);
}
