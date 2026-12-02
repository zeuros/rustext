//! Sublime Text's session: the folder, the tabs with their selections, folds and scroll, written
//! as lines of tab-separated fields so the host stores it as one string. Tabs without a file are
//! left out, and so are unsaved edits: a tab reopens its file as it is on disk.

use std::path::PathBuf;

const HEADER: &str = "rustext-session 1";

/// What a tab showed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabSession {
    pub path: PathBuf,
    /// Anchor and head char offsets, primary first.
    pub selections: Vec<(usize, usize)>,
    pub folded_header_lines: Vec<usize>,
    pub scroll_offset_px: (f32, f32),
}

/// What the window showed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub folder: Option<PathBuf>,
    pub shows_sidebar: bool,
    pub tabs: Vec<TabSession>,
    pub active: usize,
}

impl Session {
    /// The session as text; paths holding a tab or a line ending are left out.
    pub fn to_text(&self) -> String {
        let mut lines = vec![HEADER.to_string()];
        if let Some(folder) = self.folder.as_ref().and_then(|folder| storable(folder)) {
            lines.push(format!("folder\t{folder}"));
        }
        lines.push(format!("sidebar\t{}", u8::from(self.shows_sidebar)));
        lines.push(format!("active\t{}", self.active));
        for tab in &self.tabs {
            let Some(path) = storable(&tab.path) else { continue };
            let selections: Vec<String> =
                tab.selections.iter().map(|(anchor, head)| format!("{anchor}:{head}")).collect();
            let folds: Vec<String> = tab.folded_header_lines.iter().map(usize::to_string).collect();
            let (scroll_x, scroll_y) = tab.scroll_offset_px;
            lines.push(format!("tab\t{path}\t{}\t{}\t{scroll_x}\t{scroll_y}", selections.join(","), folds.join(",")));
        }
        lines.join("\n")
    }

    /// The session written by [`Session::to_text`]; `None` for another format. Fields that do not
    /// parse are left at their default.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return None;
        }
        let mut session = Self::default();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["folder", folder] => session.folder = Some(PathBuf::from(folder)),
                ["sidebar", shows] => session.shows_sidebar = *shows == "1",
                ["active", active] => session.active = active.parse().unwrap_or(0),
                ["tab", path, selections, folds, scroll_x, scroll_y] => session.tabs.push(TabSession {
                    path: PathBuf::from(path),
                    selections: selections.split(',').filter_map(parse_selection).collect(),
                    folded_header_lines: folds.split(',').filter_map(|line| line.parse().ok()).collect(),
                    scroll_offset_px: (scroll_x.parse().unwrap_or(0.0), scroll_y.parse().unwrap_or(0.0)),
                }),
                _ => {}
            }
        }
        session.active = session.active.min(session.tabs.len().saturating_sub(1));
        Some(session)
    }
}

fn storable(path: &std::path::Path) -> Option<&str> {
    path.to_str().filter(|path| !path.contains(['\t', '\n', '\r']))
}

fn parse_selection(selection: &str) -> Option<(usize, usize)> {
    let (anchor, head) = selection.split_once(':')?;
    Some((anchor.parse().ok()?, head.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(path: &str) -> TabSession {
        TabSession {
            path: PathBuf::from(path),
            selections: vec![(3, 7), (10, 10)],
            folded_header_lines: vec![4, 19],
            scroll_offset_px: (0.0, 152.5),
        }
    }

    #[test]
    fn a_session_reads_back_as_written() {
        let session = Session {
            folder: Some("/work".into()),
            shows_sidebar: true,
            tabs: vec![tab("/work/a.rs"), tab("/b.rs")],
            active: 1,
        };

        assert_eq!(Session::parse(&session.to_text()), Some(session));
    }

    #[test]
    fn a_path_holding_a_tab_is_left_out() {
        let session = Session { tabs: vec![tab("/odd\tname.rs"), tab("/b.rs")], ..Session::default() };

        let read = Session::parse(&session.to_text()).unwrap();

        assert_eq!(read.tabs, [tab("/b.rs")]);
    }

    #[test]
    fn another_format_is_not_a_session() {
        assert_eq!(Session::parse("{\"tabs\": []}"), None);
    }

    #[test]
    fn the_active_tab_is_kept_among_the_tabs_read() {
        let read = Session::parse("rustext-session 1\nactive\t5\ntab\t/a.rs\t\t\t0\t0").unwrap();

        assert_eq!(read.active, 0);
    }
}
