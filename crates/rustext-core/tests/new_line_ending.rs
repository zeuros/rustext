//! The line ending of the line breaks commands write (`EditingConfig::new_line_ending`, D50).

use rustext_core::{
    Command, EditingConfig, EditorState, LineEnding, NewLineEnding, Selections, Text, VerticalDirection,
};

const FROM_TEXT_LF: NewLineEnding = NewLineEnding::FromText { when_none: LineEnding::Lf };
const FROM_TEXT_CRLF: NewLineEnding = NewLineEnding::FromText { when_none: LineEnding::CrLf };

/// The text after `command` runs with the cursor at `cursor`.
fn after(content: &str, cursor: usize, new_line_ending: NewLineEnding, command: Command) -> String {
    let config = EditingConfig { new_line_ending, ..EditingConfig::default() };
    let mut state = EditorState::new(content).with_config(config);
    state.execute(Command::SetSelections(Selections::cursor(cursor)));

    state.execute(command);
    state.text().to_string()
}

#[test]
fn enter_follows_the_text_line_ending_by_default() {
    assert_eq!(EditingConfig::default().new_line_ending, FROM_TEXT_LF);
    assert_eq!(after("a\r\nb", 4, FROM_TEXT_LF, Command::Newline), "a\r\nb\r\n");
}

#[test]
fn enter_in_a_text_without_line_break_uses_the_fallback() {
    assert_eq!(after("ab", 1, FROM_TEXT_CRLF, Command::Newline), "a\r\nb");
}

#[test]
fn enter_with_a_fixed_line_ending_ignores_the_text_line_ending() {
    let fixed_lf = NewLineEnding::Fixed(LineEnding::Lf);

    assert_eq!(after("a\r\nb", 4, fixed_lf, Command::Newline), "a\r\nb\n");
}

#[test]
fn paste_writes_its_line_breaks_in_the_text_line_ending() {
    assert_eq!(after("a\r\nb", 4, FROM_TEXT_LF, Command::Paste("x\ny\r\nz".into())), "a\r\nbx\r\ny\r\nz");
}

#[test]
fn paste_with_a_fixed_line_ending_writes_its_line_breaks_in_it() {
    let fixed_crlf = NewLineEnding::Fixed(LineEnding::CrLf);

    assert_eq!(after("a\nb", 3, fixed_crlf, Command::Paste("x\ny".into())), "a\nbx\r\ny");
}

#[test]
fn pasted_whole_lines_end_with_the_new_line_ending() {
    let config = EditingConfig { new_line_ending: NewLineEnding::Fixed(LineEnding::CrLf), ..EditingConfig::default() };
    let mut state = EditorState::new("a\nb").with_config(config);
    state.execute(Command::Copy);
    state.execute(Command::SetSelections(Selections::cursor(2)));

    state.execute(Command::Paste("a\n".into()));

    assert_eq!(state.text().to_string(), "a\na\r\nb");
}

#[test]
fn typed_line_breaks_take_the_new_line_ending() {
    let fixed_crlf = NewLineEnding::Fixed(LineEnding::CrLf);

    assert_eq!(after("", 0, fixed_crlf, Command::Type("x\ny".into())), "x\r\ny");
}

#[test]
fn snippet_line_breaks_take_the_new_line_ending() {
    let snippet = Command::InsertSnippet { snippet: "{\n\t$0\n}".into(), replaced_before_cursor: 0 };

    assert_eq!(after("a\r\n", 0, FROM_TEXT_LF, snippet), "{\r\n\t\r\n}a\r\n");
}

#[test]
fn a_new_line_below_takes_the_new_line_ending() {
    let fixed_crlf = NewLineEnding::Fixed(LineEnding::CrLf);

    assert_eq!(after("a\nb", 0, fixed_crlf, Command::InsertLine(VerticalDirection::Down)), "a\r\n\nb");
}

#[test]
fn copied_lines_take_the_new_line_ending() {
    let fixed_crlf = NewLineEnding::Fixed(LineEnding::CrLf);

    assert_eq!(after("a\nb", 0, fixed_crlf, Command::CopyLines(VerticalDirection::Down)), "a\r\na\nb");
}

#[test]
fn moved_lines_keep_the_text_line_ending() {
    let fixed_crlf = NewLineEnding::Fixed(LineEnding::CrLf);

    assert_eq!(after("a\nb", 0, fixed_crlf, Command::MoveLines(VerticalDirection::Down)), "b\na");
}

#[test]
fn normalizing_rewrites_every_line_break() {
    assert_eq!(LineEnding::CrLf.normalized("a\nb\r\nc\n"), "a\r\nb\r\nc\r\n");
    assert_eq!(LineEnding::Lf.normalized("a\r\nb\rc"), "a\nb\rc");
}

#[test]
fn the_fixed_preference_does_not_depend_on_the_text() {
    let fixed_lf = NewLineEnding::Fixed(LineEnding::Lf);

    assert_eq!(fixed_lf.for_text(&Text::new("a\r\nb")), LineEnding::Lf);
}
