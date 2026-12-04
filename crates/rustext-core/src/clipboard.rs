//! What a copy takes: the ranges, their plain text, and their text as coloured HTML for a
//! rich-text paste (a mail, a document, a slide).

use std::fmt::Write as _;

use crate::edit::{EditContext, covered_lines};
use crate::selection::Selection;
use crate::style::{LineStyler, Rgba, StyledSpan, TextStyle};
use crate::text::Text;

/// What a copy or cut puts on the clipboard. `is_whole_lines` marks a copy of whole lines made
/// with empty selections: pasting it with an empty selection inserts it above the cursor's line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardContent {
    pub text: String,
    pub is_whole_lines: bool,
}

/// What a copy takes, as char ranges of the text: the non-empty selections, or the content
/// (without line ending) of each line a cursor is on when every selection is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedRanges {
    /// `(start, end)` char offsets, in text order; the clipboard puts a line break between them.
    pub ranges: Vec<(usize, usize)>,
    pub is_whole_lines: bool,
}

impl CopiedRanges {
    /// How many chars the ranges hold, line endings between them left out.
    pub fn char_count(&self) -> usize {
        self.ranges.iter().map(|(start, end)| end - start).sum()
    }
}

/// The ranges a copy takes; `None` when it takes nothing (empty selections without
/// `empty_selection_clipboard`).
pub fn copied_ranges(context: &EditContext) -> Option<CopiedRanges> {
    let text = context.text;
    let all_empty = context.selections.iter().all(Selection::is_empty);
    if all_empty && !context.config.empty_selection_clipboard {
        return None;
    }

    if all_empty {
        let ranges = covered_lines(text, context.selections)
            .into_iter()
            .map(|line| (text.line_start(line), text.line_content_end(line)))
            .collect();
        return Some(CopiedRanges { ranges, is_whole_lines: true });
    }
    let ranges = context
        .selections
        .iter()
        .filter(|selection| !selection.is_empty())
        .map(|selection| (selection.start(), selection.end()))
        .collect();
    Some(CopiedRanges { ranges, is_whole_lines: false })
}

/// The text a copy takes: the selections joined with line breaks, or the cursors' whole lines.
pub fn copied_content(context: &EditContext) -> Option<ClipboardContent> {
    let line_ending = context.text.line_ending().as_str();
    let copied = copied_ranges(context)?;

    let parts = copied.ranges.iter().map(|&(start, end)| context.text.slice(start, end));
    let text = if copied.is_whole_lines {
        parts.map(|line| line + line_ending).collect()
    } else {
        parts.collect::<Vec<_>>().join(line_ending)
    };
    Some(ClipboardContent { text, is_whole_lines: copied.is_whole_lines })
}

/// The colors of chars no styled span covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HtmlColors {
    pub foreground: Rgba,
    pub background: Rgba,
}

/// `ranges` of `text` as HTML colored by `styler`, for the clipboard's `text/html` next to the
/// plain text: a `<div>` with the default colors and `white-space: pre` holding one `<div>` per
/// line. A range ending at the start of a line adds no empty line, as its plain text ends with
/// a line break.
pub fn styled_html(
    text: &Text,
    ranges: &[(usize, usize)],
    mut styler: Option<&mut (dyn LineStyler + '_)>,
    colors: HtmlColors,
) -> String {
    let mut html = format!(
        "<div style=\"color: {};background-color: {};font-family: monospace;white-space: pre;\">",
        css_color(colors.foreground),
        css_color(colors.background)
    );

    for &(start, end) in ranges {
        let first = text.position(start);
        let last = text.position(end);
        for line in first.line..=last.line {
            if line == last.line && line > first.line && last.column == 0 {
                break;
            }
            let chars: Vec<char> = text.line_content(line).chars().collect();
            let from_column = if line == first.line { first.column.min(chars.len()) } else { 0 };
            let to_column = if line == last.line { last.column.min(chars.len()) } else { chars.len() };
            let spans = styler.as_deref_mut().map(|styler| styler.style_line(text, line)).unwrap_or_default();
            html.push_str("<div>");
            push_line(&mut html, &chars[from_column..to_column], from_column, &spans);
            html.push_str("</div>");
        }
    }

    html.push_str("</div>");
    html
}

/// The chars of a line from `first_column` on, each span's part among them in a `<span>`.
fn push_line(html: &mut String, chars: &[char], first_column: usize, spans: &[StyledSpan]) {
    if chars.is_empty() {
        html.push_str("<br>");
        return;
    }

    let end_column = first_column + chars.len();
    let mut column = first_column;
    for span in spans {
        let span_start = span.start_column.max(column);
        let span_end = span.end_column.min(end_column);
        if span_start >= span_end {
            continue;
        }
        push_escaped(html, &chars[column - first_column..span_start - first_column]);
        let css = css_style(&span.style);
        let part = &chars[span_start - first_column..span_end - first_column];
        if css.is_empty() {
            push_escaped(html, part);
        } else {
            let _ = write!(html, "<span style=\"{css}\">");
            push_escaped(html, part);
            html.push_str("</span>");
        }
        column = span_end;
    }
    push_escaped(html, &chars[column - first_column..]);
}

fn push_escaped(html: &mut String, chars: &[char]) {
    for &character in chars {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(character),
        }
    }
}

fn css_style(style: &TextStyle) -> String {
    let mut css = String::new();
    if let Some(foreground) = style.foreground {
        let _ = write!(css, "color: {};", css_color(foreground));
    }
    if let Some(background) = style.background {
        let _ = write!(css, "background-color: {};", css_color(background));
    }
    if style.bold {
        css.push_str("font-weight: bold;");
    }
    if style.italic {
        css.push_str("font-style: italic;");
    }
    let decorations: Vec<&str> = [(style.underline, "underline"), (style.strikethrough, "line-through")]
        .into_iter()
        .filter_map(|(is_on, name)| is_on.then_some(name))
        .collect();
    if !decorations.is_empty() {
        let _ = write!(css, "text-decoration: {};", decorations.join(" "));
    }
    css
}

fn css_color(color: Rgba) -> String {
    let Rgba { red, green, blue, alpha } = color;
    if alpha == 255 {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("rgba({red}, {green}, {blue}, {:.3})", f32::from(alpha) / 255.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selections;
    use crate::state::EditorState;

    const COLORS: HtmlColors = HtmlColors { foreground: Rgba::hex(0x000000), background: Rgba::hex(0xffffff) };
    const RED: Rgba = Rgba::hex(0xff0000);

    /// Colors each `fn` red.
    struct KeywordStyler;

    impl LineStyler for KeywordStyler {
        fn style_line(&mut self, text: &Text, line: usize) -> Vec<StyledSpan> {
            let chars: Vec<char> = text.line_content(line).chars().collect();
            (0..chars.len().saturating_sub(1))
                .filter(|&column| chars[column] == 'f' && chars[column + 1] == 'n')
                .map(|column| StyledSpan {
                    start_column: column,
                    end_column: column + 2,
                    style: TextStyle { foreground: Some(RED), ..TextStyle::default() },
                })
                .collect()
        }

        fn invalidate_from(&mut self, _first_changed_line: usize) {}
    }

    fn html(content: &str, ranges: &[(usize, usize)]) -> String {
        styled_html(&Text::new(content), ranges, Some(&mut KeywordStyler), COLORS)
    }

    /// The lines inside the outer `<div>`.
    fn body(html: &str) -> &str {
        let after_open = &html[html.find('>').expect("outer div") + 1..];
        after_open.strip_suffix("</div>").expect("outer div closed")
    }

    #[test]
    fn the_outer_div_has_the_default_colors_and_keeps_whitespace() {
        let html = html("x", &[(0, 1)]);
        assert!(html.starts_with(
            "<div style=\"color: #000000;background-color: #ffffff;font-family: monospace;white-space: pre;\">"
        ));
    }

    #[test]
    fn styled_spans_are_colored_and_the_rest_is_left_plain() {
        let html = html("fn main", &[(0, 7)]);
        assert_eq!(body(&html), "<div><span style=\"color: #ff0000;\">fn</span> main</div>");
    }

    #[test]
    fn a_span_cut_by_the_range_keeps_its_color_on_the_copied_part() {
        let html = html("fn main", &[(1, 4)]);
        assert_eq!(body(&html), "<div><span style=\"color: #ff0000;\">n</span> m</div>");
    }

    #[test]
    fn html_special_chars_are_escaped() {
        let html = html("a<b>&\"c\"", &[(0, 9)]);
        assert_eq!(body(&html), "<div>a&lt;b&gt;&amp;&quot;c&quot;</div>");
    }

    #[test]
    fn each_line_is_a_div_and_an_empty_line_holds_a_break() {
        let html = html("a\n\nb", &[(0, 4)]);
        assert_eq!(body(&html), "<div>a</div><div><br></div><div>b</div>");
    }

    #[test]
    fn a_range_ending_at_a_line_start_adds_no_empty_line() {
        let html = html("a\nb\nc", &[(0, 4)]);
        assert_eq!(body(&html), "<div>a</div><div>b</div>");
    }

    #[test]
    fn crlf_line_endings_stay_out_of_the_html() {
        let html = html("a\r\nb", &[(0, 4)]);
        assert_eq!(body(&html), "<div>a</div><div>b</div>");
    }

    #[test]
    fn each_range_starts_a_new_line() {
        let html = html("ab cd", &[(0, 2), (3, 5)]);
        assert_eq!(body(&html), "<div>ab</div><div>cd</div>");
    }

    #[test]
    fn without_a_styler_every_char_has_the_default_color() {
        let html = styled_html(&Text::new("fn"), &[(0, 2)], None, COLORS);
        assert_eq!(body(&html), "<div>fn</div>");
    }

    #[test]
    fn font_styles_and_translucent_colors_become_css() {
        let style = TextStyle {
            foreground: None,
            background: Some(RED.with_alpha(51)),
            bold: true,
            italic: true,
            underline: true,
            strikethrough: true,
        };
        assert_eq!(
            css_style(&style),
            "background-color: rgba(255, 0, 0, 0.200);font-weight: bold;font-style: italic;\
             text-decoration: underline line-through;"
        );
    }

    #[test]
    fn empty_selections_copy_the_content_of_their_lines() {
        let mut state = EditorState::new("ab\r\ncd\r\nef");
        state.execute(crate::state::Command::SetSelections(Selections::cursor(5)));
        let copied = copied_ranges(&state.context()).expect("copied");
        assert_eq!(copied, CopiedRanges { ranges: vec![(4, 6)], is_whole_lines: true });
    }
}
