//! Editing options: small typed structs with defaults (DECISIONS D12).

use crate::indentation::Indentation;
use crate::text::{LineEnding, Text};
use crate::words::WordDefinition;

/// How a paste with as many lines as there are cursors is spread (Monaco's `multiCursorPaste`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MultiCursorPaste {
    /// One line per cursor.
    #[default]
    Spread,
    /// The whole text at every cursor.
    Full,
}

/// When to insert a closing bracket or quote after typing an opening one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutoClosing {
    Always,
    /// Only when the char after the cursor is whitespace, a closing bracket, or the line end.
    #[default]
    BeforeWhitespace,
    Never,
}

/// The line ending of the line breaks the editor writes: Enter, a new line above or below, a
/// copied line, the final newline, and every line break in pasted, typed or snippet text (D50).
/// Lines moved or sorted keep the text's own line ending.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NewLineEnding {
    /// The text's line ending (its first line break), `when_none` while it has no line break:
    /// a new or one-line file.
    FromText { when_none: LineEnding },
    /// Always this one, whatever the text uses (a host preference such as GitCraft's
    /// `editorEol`).
    Fixed(LineEnding),
}

impl Default for NewLineEnding {
    fn default() -> Self {
        NewLineEnding::FromText { when_none: LineEnding::Lf }
    }
}

impl NewLineEnding {
    /// The line ending a new line break in `text` gets.
    pub fn for_text(self, text: &Text) -> LineEnding {
        match self {
            NewLineEnding::FromText { when_none } => text.line_ending_of(0).unwrap_or(when_none),
            NewLineEnding::Fixed(line_ending) => line_ending,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "predates the complexity lints (D28)")]
pub struct EditingConfig {
    pub indentation: Indentation,
    pub words: WordDefinition,
    pub read_only: bool,
    /// Copy / cut with an empty selection takes the whole line.
    pub empty_selection_clipboard: bool,
    pub multi_cursor_paste: MultiCursorPaste,
    /// Backspace in leading spaces deletes back to the previous tab stop.
    pub use_tab_stops: bool,
    pub auto_closing_brackets: AutoClosing,
    pub auto_closing_quotes: AutoClosing,
    /// Typing a closing char that was auto-inserted steps over it.
    pub auto_closing_overtype: bool,
    /// Backspace between an auto-closed pair deletes both.
    pub auto_closing_delete: bool,
    /// Typing a bracket or quote with a selection wraps the selection.
    pub auto_surround: bool,
    /// Enter keeps the indentation and indents after an opening bracket.
    pub auto_indent: bool,
    /// Typing in a tag name renames its pair (`<div>` and `</div>`).
    pub linked_editing: bool,
    pub multi_cursor_limit: usize,
    pub new_line_ending: NewLineEnding,
}

impl Default for EditingConfig {
    fn default() -> Self {
        Self {
            indentation: Indentation::default(),
            words: WordDefinition::default(),
            read_only: false,
            empty_selection_clipboard: true,
            multi_cursor_paste: MultiCursorPaste::default(),
            use_tab_stops: true,
            auto_closing_brackets: AutoClosing::default(),
            auto_closing_quotes: AutoClosing::default(),
            auto_closing_overtype: true,
            auto_closing_delete: true,
            auto_surround: true,
            auto_indent: true,
            linked_editing: false,
            multi_cursor_limit: 10_000,
            new_line_ending: NewLineEnding::default(),
        }
    }
}

/// What a language tells the editor (Monaco's `LanguageConfiguration`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageConfiguration {
    pub line_comment: Option<String>,
    pub block_comment: Option<(String, String)>,
    pub brackets: Vec<(char, char)>,
    pub auto_closing_pairs: Vec<AutoClosingPair>,
    pub surrounding_pairs: Vec<(char, char)>,
    /// Quotes that open strings, which may span lines (brackets inside aren't code).
    pub string_quotes: Vec<char>,
    /// The quote of char literals (`'x'`, `'\n'`); elsewhere it is an ordinary char (a Rust
    /// lifetime).
    pub char_quote: Option<char>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoClosingPair {
    pub open: char,
    pub close: char,
    /// Not auto-closed inside strings (e.g. `'` in prose-like contexts).
    pub not_in_string: bool,
}

impl AutoClosingPair {
    pub const fn new(open: char, close: char) -> Self {
        Self { open, close, not_in_string: false }
    }

    pub fn is_quote(&self) -> bool {
        self.open == self.close
    }
}

impl LanguageConfiguration {
    /// Brackets and quotes common to C-like languages, `//` and `/* */` comments.
    pub fn c_like() -> Self {
        Self {
            line_comment: Some("//".into()),
            block_comment: Some(("/*".into(), "*/".into())),
            string_quotes: vec!['"', '`'],
            char_quote: Some('\''),
            ..Self::plain_text()
        }
    }

    /// Brackets and quotes (auto-closed), no comments and no strings (an apostrophe in prose
    /// doesn't open one).
    pub fn plain_text() -> Self {
        let brackets = vec![('(', ')'), ('[', ']'), ('{', '}')];
        let quotes = [('"', '"'), ('\'', '\''), ('`', '`')];
        Self {
            line_comment: None,
            block_comment: None,
            auto_closing_pairs: brackets
                .iter()
                .chain(quotes.iter())
                .map(|&(open, close)| AutoClosingPair::new(open, close))
                .collect(),
            surrounding_pairs: brackets.iter().copied().chain(quotes).collect(),
            brackets,
            string_quotes: Vec::new(),
            char_quote: None,
        }
    }

    pub fn with_line_comment(self, line_comment: &str) -> Self {
        Self { line_comment: Some(line_comment.into()), ..self }
    }

    pub fn with_block_comment(self, open: &str, close: &str) -> Self {
        Self { block_comment: Some((open.into(), close.into())), ..self }
    }

    /// Strings open with any of `quotes`, and `'` no longer starts char literals.
    pub fn with_string_quotes(self, quotes: &[char]) -> Self {
        Self { string_quotes: quotes.to_vec(), char_quote: None, ..self }
    }

    pub fn without_block_comment(self) -> Self {
        Self { block_comment: None, ..self }
    }

    pub fn closing_bracket_of(&self, open: char) -> Option<char> {
        self.brackets.iter().find(|(bracket_open, _)| *bracket_open == open).map(|(_, close)| *close)
    }

    pub fn is_closing_bracket(&self, character: char) -> bool {
        self.brackets.iter().any(|(_, close)| *close == character)
    }

    pub fn is_bracket(&self, character: char) -> bool {
        self.brackets.iter().any(|&(open, close)| open == character || close == character)
    }
}

impl Default for LanguageConfiguration {
    fn default() -> Self {
        Self::plain_text()
    }
}
