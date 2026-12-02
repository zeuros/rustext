//! The editor page's session, saved by eframe when the playground closes and read when it starts
//! without a file: the folder, the sidebar, and each file tab's selections, folds and scroll.

use rustext_syntax::LanguageRegistry;
use rustext_workspace::Session;

use super::Documents;
use crate::editor_page::EditorPage;
use crate::theme_choice::ThemeChoice;

/// The key the session is stored under.
pub const STORAGE_KEY: &str = "editor-session";

impl Documents {
    pub fn session(&self) -> Session {
        let tabs: Vec<_> = self.tabs.iter().filter_map(EditorPage::tab_session).collect();
        let active_path = self.tabs.get(self.active).and_then(EditorPage::path);
        Session {
            folder: self.folder().map(std::path::Path::to_path_buf),
            shows_sidebar: self.shows_sidebar,
            active: tabs.iter().position(|tab| Some(tab.path.as_path()) == active_path).unwrap_or(0),
            tabs,
        }
    }

    /// The documents `session` saved; files and folders gone since are left out.
    pub fn restored(languages: &LanguageRegistry, theme_choice: &ThemeChoice, session: &Session) -> Self {
        let folder = session.folder.clone().filter(|folder| folder.is_dir());
        let mut documents = Self::new(languages, Vec::new(), folder);
        documents.shows_sidebar = session.shows_sidebar;
        let mut active = 0;
        for (index, tab_session) in session.tabs.iter().enumerate() {
            let count_before = documents.tabs.len();
            documents.open(&tab_session.path, theme_choice);
            if let Some(tab) = documents.tabs.get_mut(count_before) {
                tab.restore(tab_session);
                if index == session.active {
                    active = count_before;
                }
            }
        }
        documents.active = active;
        documents.status.clear();
        documents
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restored_session_reopens_the_files_with_their_selections() {
        let languages = LanguageRegistry::new();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.rs");
        std::fs::write(&path, "fn main() {}\n").unwrap();
        let mut documents = Documents::new(&languages, Vec::new(), None);
        documents.open(&path, &ThemeChoice::Dark);
        documents.tabs[0].select_in_line(0, 3, 7);

        let restored = Documents::restored(&languages, &ThemeChoice::Dark, &documents.session());

        assert_eq!(restored.session(), documents.session());
        assert_eq!(restored.session().tabs[0].selections, [(3, 7)]);
    }

    #[test]
    fn a_file_gone_since_is_left_out() {
        let languages = LanguageRegistry::new();
        let session = Session {
            tabs: vec![rustext_workspace::TabSession { path: "/nonexistent/a.rs".into(), ..Default::default() }],
            ..Session::default()
        };

        let restored = Documents::restored(&languages, &ThemeChoice::Dark, &session);

        assert!(restored.tabs.is_empty());
    }
}
