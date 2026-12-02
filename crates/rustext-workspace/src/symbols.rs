//! Go to definition without a language server (Sublime Text's symbol index): the definitions of
//! every file of a folder, found by the tags queries of the bundled tree-sitter grammars. F12
//! looks a name up; Ctrl+Shift+R and `@` in Goto Anything rank them fuzzily.

use std::path::{Path, PathBuf};

use rustext_core::services::SymbolKind;
use rustext_core::{Range, Text};
use rustext_syntax::LanguageRegistry;

/// Files larger than this are not parsed for definitions.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// A definition in a file of the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub name: String,
    pub kind: SymbolKind,
    pub path: PathBuf,
    /// The name's range in its file.
    pub range: Range,
}

/// The definitions of a folder's files, in file order then text order.
#[derive(Clone, Debug, Default)]
pub struct SymbolIndex {
    definitions: Vec<Definition>,
}

impl SymbolIndex {
    /// Reads and parses `paths`; files without a grammar, huge or unreadable ones give nothing.
    pub fn build<P: AsRef<Path>>(languages: &LanguageRegistry, paths: impl IntoIterator<Item = P>) -> Self {
        let definitions = paths
            .into_iter()
            .filter_map(|path| {
                let path = path.as_ref().to_path_buf();
                let content = read_small(&path)?;
                let symbols = languages.definitions(&path.file_name()?.to_string_lossy(), &Text::new(&content));
                Some(symbols.into_iter().map(move |symbol| Definition {
                    name: symbol.name,
                    kind: symbol.kind,
                    path: path.clone(),
                    range: symbol.range,
                }))
            })
            .flatten()
            .collect();
        Self { definitions }
    }

    pub fn definitions(&self) -> &[Definition] {
        &self.definitions
    }

    /// The definitions named exactly `name`.
    pub fn definitions_of(&self, name: &str) -> Vec<&Definition> {
        self.definitions.iter().filter(|definition| definition.name == name).collect()
    }
}

fn read_small(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(files: &[(&str, &str)]) -> (tempfile::TempDir, SymbolIndex) {
        let root = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|(name, content)| {
                let path = root.path().join(name);
                std::fs::write(&path, content).unwrap();
                path
            })
            .collect();
        let index = SymbolIndex::build(&LanguageRegistry::new(), &paths);
        (root, index)
    }

    #[test]
    fn a_name_is_found_in_the_file_defining_it() {
        let (root, index) = index(&[("a.rs", "fn caller() { parse(); }"), ("b.rs", "\nfn parse() {}")]);

        let found = index.definitions_of("parse");

        assert_eq!(found.len(), 1);
        assert_eq!((found[0].path.as_path(), found[0].range.start.line), (root.path().join("b.rs").as_path(), 1));
    }

    #[test]
    fn definitions_of_several_languages_are_indexed() {
        let (_root, index) = index(&[("a.py", "def area():\n    pass\n"), ("b.go", "package b\nfunc Area() {}\n")]);

        let names: Vec<&str> = index.definitions().iter().map(|definition| definition.name.as_str()).collect();

        assert_eq!(names, ["area", "Area"]);
    }

    #[test]
    fn files_without_a_grammar_give_no_definitions() {
        let (_root, index) = index(&[("notes.txt", "fn parse() {}")]);

        assert!(index.definitions().is_empty());
    }
}
