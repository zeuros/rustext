//! Widgets for an open folder, over `rustext-workspace`'s logic.

mod file_explorer;
mod goto_anything;

pub use file_explorer::FileExplorer;
pub use goto_anything::{GotoAnything, GotoEvent};
