//! Folder-level logic of the rustext editor, without egui: what Sublime Text does with an open
//! folder (its sidebar, Goto Anything, Find in Files, its symbol index, its session). Widgets live in `rustext-egui::workspace`.

pub mod file_tree;
pub mod find_in_files;
pub mod fuzzy;
pub mod session;
pub mod symbols;

pub use file_tree::{FileTree, TreeEntry};
pub use find_in_files::{FileMatches, LineMatch, SearchQuery, TrigramIndex, search};
pub use fuzzy::{FuzzyMatch, GotoQuery, rank};
pub use session::{Session, TabSession};
pub use symbols::{Definition, SymbolIndex};
