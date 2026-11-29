//! The files of an open folder, as Sublime Text's sidebar shows them: `.gitignore` (and
//! `.ignore`) honored even outside a Git repository, `.git` hidden, folders before files, names
//! sorted without case.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A file or folder of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub path: PathBuf,
    pub name: String,
    /// 0 for the root's own entries.
    pub depth: usize,
    pub is_folder: bool,
}

/// The entries under a root folder, depth first, each folder followed by its content.
#[derive(Clone, Debug, Default)]
pub struct FileTree {
    root: PathBuf,
    entries: Vec<TreeEntry>,
}

impl FileTree {
    /// Reads the folder `root` from disk; unreadable entries are left out.
    pub fn scan(root: &Path) -> Self {
        let walk = ignore::WalkBuilder::new(root)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| entry.file_name() != ".git")
            .build();
        let mut entries: Vec<TreeEntry> = walk
            .filter_map(Result::ok)
            .filter(|entry| entry.depth() > 0)
            .map(|entry| TreeEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                depth: entry.depth() - 1,
                is_folder: entry.file_type().is_some_and(|file_type| file_type.is_dir()),
                path: entry.into_path(),
            })
            .collect();
        entries.sort_by_cached_key(|entry| sort_key(root, entry));
        Self { root: root.to_path_buf(), entries }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn entries(&self) -> &[TreeEntry] {
        &self.entries
    }

    /// The paths of the files, folders left out.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().filter(|entry| !entry.is_folder).map(|entry| entry.path.as_path())
    }

    /// The entries shown when only the folders in `expanded` are open: the content of a
    /// closed folder is hidden, and so is that of a folder inside it.
    pub fn visible<'a>(&'a self, expanded: &'a HashSet<PathBuf>) -> impl Iterator<Item = &'a TreeEntry> {
        let mut closed_depth = None;
        self.entries.iter().filter(move |entry| {
            if closed_depth.is_some_and(|depth| entry.depth > depth) {
                return false;
            }
            closed_depth = (entry.is_folder && !expanded.contains(&entry.path)).then_some(entry.depth);
            true
        })
    }
}

/// Orders an entry after its folder, folders before files at each level, by name without case.
fn sort_key(root: &Path, entry: &TreeEntry) -> Vec<(bool, String, String)> {
    let relative = entry.path.strip_prefix(root).unwrap_or(&entry.path);
    let names: Vec<String> = relative.iter().map(|name| name.to_string_lossy().into_owned()).collect();
    let last = names.len().saturating_sub(1);
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| (index == last && !entry.is_folder, name.to_lowercase(), name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for file in files {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            if !file.ends_with('/') {
                std::fs::write(path, "").unwrap();
            }
        }
        root
    }

    fn names(tree: &FileTree) -> Vec<String> {
        tree.entries().iter().map(|entry| format!("{}{}", "  ".repeat(entry.depth), entry.name)).collect()
    }

    #[test]
    fn folders_come_before_files_and_names_sort_without_case() {
        let root = folder(&["b.rs", "A.rs", "src/main.rs", "Docs/x.md"]);

        let tree = FileTree::scan(root.path());

        assert_eq!(names(&tree), ["Docs", "  x.md", "src", "  main.rs", "A.rs", "b.rs"]);
    }

    #[test]
    fn gitignored_files_are_left_out_without_a_git_repository() {
        let root = folder(&["target/debug/app", "keep.rs", "notes.log"]);
        std::fs::write(root.path().join(".gitignore"), "target/\n*.log\n").unwrap();

        let tree = FileTree::scan(root.path());

        assert_eq!(names(&tree), [".gitignore", "keep.rs"]);
    }

    #[test]
    fn the_git_folder_is_hidden_but_other_dotfiles_are_shown() {
        let root = folder(&[".git/HEAD", ".github/ci.yml"]);

        let tree = FileTree::scan(root.path());

        assert_eq!(names(&tree), [".github", "  ci.yml"]);
    }

    #[test]
    fn a_closed_folder_hides_its_content_and_its_subfolders() {
        let root = folder(&["a/b/c.rs", "a/d.rs", "e.rs"]);
        let tree = FileTree::scan(root.path());
        let expanded = HashSet::new();

        let shown: Vec<&str> = tree.visible(&expanded).map(|entry| entry.name.as_str()).collect();

        assert_eq!(shown, ["a", "e.rs"]);
    }

    #[test]
    fn an_open_folder_hides_the_content_of_its_closed_subfolders() {
        let root = folder(&["a/b/c.rs", "a/d.rs"]);
        let tree = FileTree::scan(root.path());
        let expanded = HashSet::from([root.path().join("a")]);

        let shown: Vec<&str> = tree.visible(&expanded).map(|entry| entry.name.as_str()).collect();

        assert_eq!(shown, ["a", "b", "d.rs"]);
    }

    #[test]
    fn files_lists_the_files_only() {
        let root = folder(&["a/b.rs", "c.rs"]);

        let tree = FileTree::scan(root.path());

        assert_eq!(tree.files().count(), 2);
    }
}
