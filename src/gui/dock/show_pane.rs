//! `repl.ui.showPane`: a fixed pane brought to the front, in the main tree or in the tree
//! of its OS window.
use super::{extensions::reveal, Layout, Pane};

impl Layout {
    /// Brings the pane `name` (one of `script_ui::SHOWABLE_PANES`) to the front: its tab
    /// and the tabs holding it become active, a folded group holding it unfolds, and its OS
    /// window comes up. A pane no tree has joins the active tabs.
    pub(super) fn show_pane(&mut self, name: &str) {
        let pane = match name {
            "timeline" => Pane::Timeline,
            "execution" => Pane::Main,
            _ => return,
        };
        self.folded_tabs.retain(|group| !group.contains(&pane));
        if let Some(tile) = self.tree.tiles.find_pane(&pane) {
            reveal(&mut self.tree, tile);
        } else if let Some((window, tile)) = self.floating.iter_mut().find_map(|window| {
            let tile = window.tree.tiles.find_pane(&pane)?;
            Some((window, tile))
        }) {
            reveal(&mut window.tree, tile);
            self.fresh.push(window.id);
        } else {
            self.dock(pane);
        }
    }
}

#[cfg(test)]
#[path = "show_pane_tests.rs"]
mod tests;
