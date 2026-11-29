//! Folder-level logic of the rustext editor, without egui: what Sublime Text does with an open
//! folder (its sidebar, Goto Anything, Find in Files). Widgets live in `rustext-egui::workspace`.

pub mod file_tree;
pub mod fuzzy;

pub use file_tree::{FileTree, TreeEntry};
pub use fuzzy::{FuzzyMatch, GotoQuery, rank};
