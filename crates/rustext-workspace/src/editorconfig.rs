//! A file's `.editorconfig` settings (tab width, indent style, line length, line ending), and
//! the editing options they set.

use std::path::Path;

use ec4rs::property::{EndOfLine, IndentStyle, MaxLineLen, TabWidth};
use rustext_core::{EditingConfig, LineEnding, NewLineEnding};

/// What the `.editorconfig` files above a file set for it; `None` where they set nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditorconfigSettings {
    /// Columns of a tab: `tab_width`, else `indent_size`.
    pub tab_width: Option<usize>,
    /// `indent_style = space` (true) or `tab` (false).
    pub insert_spaces: Option<bool>,
    /// Where a host puts a ruler (`ViewConfig::rulers`).
    pub max_line_length: Option<usize>,
    pub line_ending: Option<LineEnding>,
}

/// The settings for `file_path`, from the `.editorconfig` files in its folder and above, up to
/// one with `root = true`. Unreadable or malformed files give no settings.
pub fn editorconfig_settings(file_path: &Path) -> EditorconfigSettings {
    let Ok(mut properties) = ec4rs::properties_of(file_path) else {
        return EditorconfigSettings::default();
    };
    properties.use_fallbacks();
    EditorconfigSettings {
        tab_width: match properties.get::<TabWidth>() {
            Ok(TabWidth::Value(width)) if width > 0 => Some(width),
            _ => None,
        },
        insert_spaces: properties.get::<IndentStyle>().ok().map(|style| style == IndentStyle::Spaces),
        max_line_length: match properties.get::<MaxLineLen>() {
            Ok(MaxLineLen::Value(length)) if length > 0 => Some(length),
            _ => None,
        },
        line_ending: match properties.get::<EndOfLine>() {
            Ok(EndOfLine::Lf) => Some(LineEnding::Lf),
            Ok(EndOfLine::CrLf) => Some(LineEnding::CrLf),
            _ => None,
        },
    }
}

impl EditorconfigSettings {
    /// Sets the tab width, the indent unit and the line ending of new line breaks.
    pub fn apply(&self, config: &mut EditingConfig) {
        if let Some(tab_width) = self.tab_width {
            config.indentation.tab_size = tab_width;
        }
        if let Some(insert_spaces) = self.insert_spaces {
            config.indentation.insert_spaces = insert_spaces;
        }
        if let Some(line_ending) = self.line_ending {
            config.new_line_ending = NewLineEnding::Fixed(line_ending);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(dir: &Path, relative_path: &str, content: &str) {
        let path = dir.join(relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn reads_the_sections_matching_the_file() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            ".editorconfig",
            "root = true\n[*]\nindent_style = space\nindent_size = 2\nend_of_line = crlf\n\
             [*.rs]\nindent_size = 4\nmax_line_length = 100\n[Makefile]\nindent_style = tab\ntab_width = 8\n",
        );
        assert_eq!(
            editorconfig_settings(&dir.path().join("src/main.rs")),
            EditorconfigSettings {
                tab_width: Some(4),
                insert_spaces: Some(true),
                max_line_length: Some(100),
                line_ending: Some(LineEnding::CrLf),
            }
        );
        let makefile = editorconfig_settings(&dir.path().join("Makefile"));
        assert_eq!((makefile.tab_width, makefile.insert_spaces), (Some(8), Some(false)));
    }

    #[test]
    fn a_nested_file_overrides_the_root_one() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".editorconfig", "root = true\n[*]\nindent_size = 2\n");
        write(dir.path(), "web/.editorconfig", "[*.js]\nindent_size = 3\nmax_line_length = off\n");
        let nested = editorconfig_settings(&dir.path().join("web/app.js"));
        assert_eq!((nested.tab_width, nested.max_line_length), (Some(3), None));
        assert_eq!(editorconfig_settings(&dir.path().join("app.js")).tab_width, Some(2));
    }

    #[test]
    fn no_file_or_no_match_sets_nothing() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".editorconfig", "root = true\n[*.py]\nindent_size = 4\n");
        assert_eq!(editorconfig_settings(&dir.path().join("main.rs")), EditorconfigSettings::default());
    }

    #[test]
    fn applies_to_the_editing_options_it_sets() {
        let settings = EditorconfigSettings { tab_width: Some(8), insert_spaces: Some(false), ..Default::default() };
        let mut config = EditingConfig::default();
        settings.apply(&mut config);
        assert_eq!((config.indentation.tab_size, config.indentation.insert_spaces), (8, false));
        assert_eq!(config.new_line_ending, NewLineEnding::default());
    }
}
