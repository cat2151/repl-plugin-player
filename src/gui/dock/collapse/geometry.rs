//! Maps folded tab groups onto egui_tiles' per-frame linear shares.
use super::{Frame, Pane, Side};
use crate::gui::dock::collect_panes;
use eframe::egui;
use egui_tiles::{Container, Linear, LinearDir, Shares, Tile, TileId, Tiles, Tree};

pub(super) struct Group {
    pub tile: TileId,
    pub active: TileId,
    pub active_is_editor: bool,
    pub active_pane: Pane,
    pub key: Pane,
    pub members: Vec<Pane>,
    pub side: Side,
}

impl Group {
    pub fn contains(&self, tree: &Tree<Pane>, tab: TileId) -> bool {
        self.active == tab || tree.tiles.parent_of(tab) == Some(self.tile)
    }
}

pub(super) fn groups(tree: &Tree<Pane>) -> Vec<Group> {
    fn visit(tiles: &Tiles<Pane>, tile: TileId, side: Side, groups: &mut Vec<Group>) {
        match tiles.get_container(tile) {
            Some(Container::Tabs(tabs)) => {
                let Some(active) = tabs.next_active(tiles) else {
                    return;
                };
                if let Some(pane) = tiles.get_pane(&active) {
                    if let Some(key) = tabs.children.iter().find_map(|tab| tiles.get_pane(tab)) {
                        let mut members = vec![];
                        collect_panes(tiles, tile, &mut members);
                        members.sort_unstable();
                        groups.push(Group {
                            tile,
                            active,
                            active_is_editor: *pane == Pane::Editor,
                            active_pane: pane.clone(),
                            key: key.clone(),
                            members,
                            side,
                        });
                    }
                } else {
                    visit(tiles, active, Side::Top, groups);
                }
            }
            Some(Container::Linear(split)) => {
                let children = visible_children(tiles, split);
                for (index, &child) in children.iter().enumerate() {
                    let side = match split.dir {
                        LinearDir::Horizontal if index + 1 == children.len() => Side::Right,
                        LinearDir::Horizontal => Side::Left,
                        LinearDir::Vertical => Side::Top,
                    };
                    visit(tiles, child, side, groups);
                }
            }
            Some(Container::Grid(grid)) => {
                for &child in grid
                    .children()
                    .filter(|&&id| tiles.is_visible_in_layout(id))
                {
                    visit(tiles, child, Side::Top, groups);
                }
            }
            None => {}
        }
    }
    let mut found = vec![];
    if let Some(root) = tree.root.filter(|&id| tree.is_visible_in_layout(id)) {
        visit(&tree.tiles, root, Side::Top, &mut found);
    }
    found
}

fn visible_children(tiles: &Tiles<Pane>, split: &Linear) -> Vec<TileId> {
    split
        .children
        .iter()
        .copied()
        .filter(|&id| tiles.is_visible_in_layout(id))
        .collect()
}

#[derive(Default)]
pub(super) struct Geometry {
    shares: Vec<(TileId, Shares)>,
    measured_grid_cells: Vec<(TileId, egui::Vec2)>,
}

pub(super) fn apply(
    tree: &mut Tree<Pane>,
    frame: &mut Frame,
    size: egui::Vec2,
    bar: f32,
    gap: f32,
) -> Geometry {
    let mut original = Geometry::default();
    if let Some(root) = tree.root.filter(|_| !frame.folded.is_empty()) {
        original.visit(&mut tree.tiles, frame, root, size, bar, gap);
    }
    original
}

impl Geometry {
    fn visit(
        &mut self,
        tiles: &mut Tiles<Pane>,
        frame: &mut Frame,
        tile: TileId,
        mut size: egui::Vec2,
        bar: f32,
        gap: f32,
    ) {
        match tiles.get_container(tile) {
            Some(Container::Linear(split)) => {
                let children = visible_children(tiles, split);
                let axis = usize::from(split.dir == LinearDir::Vertical);
                let available =
                    (size[axis] - gap * children.len().saturating_sub(1) as f32).max(0.0);
                let lengths = if children.iter().any(|&id| frame.folded(id)) {
                    let lengths = folded_lengths(&split.shares, &children, frame, available, bar);
                    self.shares.push((tile, split.shares.clone()));
                    frame.fixed_splits.insert(tile);
                    if let Some(Tile::Container(Container::Linear(split))) = tiles.get_mut(tile) {
                        for (&id, &length) in children.iter().zip(&lengths) {
                            split.shares.set_share(id, length);
                        }
                    }
                    lengths
                } else {
                    split.shares.split(&children, available)
                };
                for (child, length) in children.into_iter().zip(lengths) {
                    size[axis] = length;
                    self.visit(tiles, frame, child, size, bar, gap);
                }
            }
            Some(Container::Tabs(tabs)) => {
                if let Some(child) = tabs.next_active(tiles).filter(|_| !frame.folded(tile)) {
                    size.y = (size.y - bar).max(0.0);
                    self.visit(tiles, frame, child, size, bar, gap);
                }
            }
            Some(Container::Grid(grid)) => {
                // A grid cell can contain its own split. Use the size egui_tiles measured for
                // that cell and settle again if its grid's tracks change on this pass.
                let children: Vec<_> = grid.children().copied().collect();
                for child in children {
                    let nested = match tiles.get_container(child) {
                        Some(Container::Tabs(tabs)) => tabs
                            .next_active(tiles)
                            .is_some_and(|tab| tiles.get_container(tab).is_some()),
                        Some(_) => true,
                        None => false,
                    };
                    if nested {
                        let measured = tiles
                            .rect(child)
                            .map_or(egui::Vec2::ZERO, |rect| rect.size());
                        self.measured_grid_cells.push((child, measured));
                        self.visit(tiles, frame, child, measured, bar, gap);
                    }
                }
            }
            None => {}
        }
    }
}

fn folded_lengths(
    shares: &Shares,
    children: &[TileId],
    frame: &Frame,
    available: f32,
    bar: f32,
) -> Vec<f32> {
    let open: Vec<_> = children
        .iter()
        .copied()
        .filter(|&id| !frame.folded(id))
        .collect();
    let folded = children.len() - open.len();
    let fixed = bar.min(available / folded as f32);
    let free = (available - fixed * folded as f32).max(0.0);
    let mut open_lengths = shares.split(&open, free).into_iter();
    let mut lengths: Vec<_> = children
        .iter()
        .map(|&id| {
            if frame.folded(id) {
                fixed
            } else {
                open_lengths.next().unwrap_or_default()
            }
        })
        .collect();
    // The last folded tile absorbs unused space because egui_tiles fills the split.
    // Its header still draws and accepts clicks only within the usual strip.
    if let Some(last) = lengths.last_mut().filter(|_| open.is_empty()) {
        *last += free;
    }
    lengths
}

pub(super) fn restore(tree: &mut Tree<Pane>, original: Geometry, ctx: &egui::Context) {
    for (id, mut shares) in original.shares {
        if let Some(Container::Linear(split)) = tree.tiles.get_container(id) {
            // Docking onto a child may have wrapped it in a new split. Carry its
            // original share to that wrapper just as egui_tiles does during the drop.
            for &child in &split.children {
                let old = tree.tiles.get_container(child).and_then(|wrapper| {
                    wrapper.children().find(|&&old| {
                        !split.children.contains(&old) && shares.iter().any(|(&key, _)| key == old)
                    })
                });
                if let Some(&old) = old {
                    shares.replace_with(old, child);
                }
            }
        }
        if let Some(Tile::Container(Container::Linear(split))) = tree.tiles.get_mut(id) {
            split.shares = shares;
        }
    }
    if original
        .measured_grid_cells
        .iter()
        .any(|&(cell, measured)| {
            tree.tiles
                .rect(cell)
                .is_some_and(|rect| (rect.size() - measured).abs().max_elem() > 0.1)
        })
    {
        ctx.request_repaint();
    }
}
