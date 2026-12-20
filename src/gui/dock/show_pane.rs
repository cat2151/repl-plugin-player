//! `repl.ui.showPane`: a fixed pane or an enabled extension's own pane brought to the
//! front, in the main tree or in the tree of its OS window, or opened again if closed;
//! `repl.ui.closeAllPanes`; and an extension turned on while the app runs.
use super::{Layout, Pane, extensions::reveal, file::VIEWS};
use egui_tiles::Tree;

impl Layout {
    /// Brings the pane `name` (a view of `file::VIEWS` or an enabled extension's view) to
    /// the front: its tab and the tabs holding it become active, a folded group holding it
    /// unfolds, and its OS window comes up. A pane no tree has joins the active tabs.
    pub(in crate::gui) fn show_pane(&mut self, name: &str) {
        let pane = match VIEWS.iter().find(|(view, _)| *view == name) {
            Some((_, pane)) => pane.clone(),
            None if self.extensions.iter().any(|enabled| enabled == name) => {
                Pane::Extension(name.into())
            }
            None => return,
        };
        if !self.bring_front(&pane) {
            self.dock(pane);
        }
    }

    /// Returns false when no tree has `pane`.
    pub(super) fn bring_front(&mut self, pane: &Pane) -> bool {
        self.folded_tabs.retain(|group| !group.contains(pane));
        if let Some(tile) = self.tree.tiles.find_pane(pane) {
            reveal(&mut self.tree, tile);
        } else if let Some((window, tile)) = self.floating.iter_mut().find_map(|window| {
            let tile = window.tree.tiles.find_pane(pane)?;
            Some((window, tile))
        }) {
            reveal(&mut window.tree, tile);
            self.fresh.push(window.id);
        } else {
            return false;
        }
        true
    }

    /// Closes every pane of the main tree and the OS windows, as their tabs' × would.
    pub(in crate::gui) fn close_all_panes(&mut self) {
        self.tree = Tree::empty(self.tree.id());
        self.floating.clear();
        self.folded_tabs.clear();
    }

    /// Lets the extension `name` have panes from now on, without docking one.
    pub(in crate::gui) fn enable_extension(&mut self, name: &str) {
        if !self.extensions.iter().any(|enabled| enabled == name) {
            self.extensions.push(name.to_owned());
        }
    }

    /// Whether the main tree or an OS window has `pane`.
    pub(super) fn has_pane(&self, pane: &Pane) -> bool {
        self.tree.tiles.find_pane(pane).is_some() || self.floating_panes().contains(pane)
    }
}

#[cfg(test)]
#[path = "show_pane_tests.rs"]
mod tests;
