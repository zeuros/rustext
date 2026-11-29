//! Sublime Text's sidebar: the open folder's tree, a click on a folder opens or closes it, a
//! click on a file asks the host to open it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rustext_workspace::{FileTree, TreeEntry};

/// Indent of a nesting level, in points.
const INDENT: f32 = 12.0;

pub struct FileExplorer {
    tree: FileTree,
    expanded: HashSet<PathBuf>,
}

impl FileExplorer {
    /// Scans `root`; its folders start closed.
    pub fn new(root: &Path) -> Self {
        Self { tree: FileTree::scan(root), expanded: HashSet::new() }
    }

    pub fn tree(&self) -> &FileTree {
        &self.tree
    }

    /// Reads the folder again, after files were saved or changed outside, keeping open folders.
    pub fn rescan(&mut self) {
        self.tree = FileTree::scan(self.tree.root());
    }

    /// Opens the folders holding `path`, so its entry is shown.
    pub fn reveal(&mut self, path: &Path) {
        let root = self.tree.root().to_path_buf();
        let folders = path.ancestors().skip(1).take_while(|folder| folder.starts_with(&root) && *folder != root);
        self.expanded.extend(folders.map(Path::to_path_buf));
    }

    /// Draws the tree, `active` highlighted; returns the file clicked.
    pub fn show(&mut self, ui: &mut egui::Ui, active: Option<&Path>) -> Option<PathBuf> {
        let shown: Vec<TreeEntry> = self.tree.visible(&self.expanded).cloned().collect();
        let mut clicked = None;
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            for entry in &shown {
                if let Some(file) = self.show_entry(ui, entry, active) {
                    clicked = Some(file);
                }
            }
        });
        clicked
    }

    fn show_entry(&mut self, ui: &mut egui::Ui, entry: &TreeEntry, active: Option<&Path>) -> Option<PathBuf> {
        let is_open = self.expanded.contains(&entry.path);
        let clicked = ui
            .horizontal(|ui| {
                ui.add_space(entry.depth as f32 * INDENT);
                let (_, arrow) = ui.allocate_exact_size(egui::vec2(INDENT, INDENT), egui::Sense::click());
                if entry.is_folder {
                    egui::collapsing_header::paint_default_icon(ui, f32::from(u8::from(is_open)), &arrow);
                }
                let name = ui.selectable_label(active == Some(entry.path.as_path()), &entry.name);
                arrow.clicked() || name.clicked()
            })
            .inner;
        if !clicked {
            return None;
        }

        if !entry.is_folder {
            return Some(entry.path.clone());
        }
        if is_open {
            self.expanded.remove(&entry.path);
        } else {
            self.expanded.insert(entry.path.clone());
        }
        None
    }
}
