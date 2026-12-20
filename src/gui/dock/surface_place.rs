//! Where each `repl.ui.surface` was last, by its id, so one shown again opens there. Only
//! the auto layout saves the places; a place never makes a pane by itself.
use super::collapse::saved::pane_identity;
use super::extensions::{reveal, tabs_of};
use super::{Float, Layout, Pane, collect_panes};
use eframe::egui::Rect;
use egui_tiles::{Container, Linear, LinearDir, Tile, TileId, Tiles, Tree};
use std::collections::BTreeMap;
use toml::Value;

pub(super) const KEY: &str = "surface_places";

pub(super) type Places = BTreeMap<String, Place>;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    /// An OS window, at its outer position and inner size once it was drawn.
    Window(Option<Rect>),
    Docked(Docked),
}

/// A place in the main tree, told by the panes around it: tile ids do not outlive a run,
/// and a split left with one child is dissolved.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Docked {
    /// The split it was a child of; `None` for tabs.
    split: Option<LinearDir>,
    /// The other panes of that container, as `identity` has them, in tree order.
    before: Vec<Value>,
    after: Vec<Value>,
    /// Its part of the split's length, between 0 and 1.
    share: f32,
}

fn identity(pane: &Pane) -> Option<Value> {
    match pane {
        Pane::Surface(id) => Some(Value::Table(toml::Table::from_iter([(
            "surface".into(),
            Value::String(id.clone()),
        )]))),
        _ => pane_identity(pane),
    }
}

fn identities(tiles: &Tiles<Pane>, ids: &[TileId]) -> Vec<Value> {
    let mut panes = vec![];
    for &id in ids {
        collect_panes(tiles, id, &mut panes);
    }
    panes.iter().filter_map(identity).collect()
}

impl Layout {
    /// Notes the place of every surface the layout has. It runs every frame, as a tab's ×
    /// removes the pane while the tree is drawn.
    pub(super) fn remember_surfaces(&mut self) {
        let docked = self.tree.tiles.iter().filter_map(|(&tile, entry)| {
            let Tile::Pane(Pane::Surface(id)) = entry else {
                return None;
            };
            let place = Place::Docked(Docked::of(&self.tree.tiles, tile));
            Some((id.clone(), place))
        });
        let floating = self.floating.iter().flat_map(|float| {
            let rect = self.seen.get(&float.id).or(self.placed.get(&float.id));
            let rect = rect.copied();
            float
                .panes()
                .into_iter()
                .filter_map(move |pane| match pane {
                    Pane::Surface(id) => Some((id, Place::Window(rect))),
                    _ => None,
                })
        });
        let places: Vec<_> = docked.chain(floating).collect();
        self.surfaces.extend(places);
    }

    /// Puts the pane of a newly shown surface where it last was, or in its own OS window.
    pub(super) fn open_surface(&mut self, id: String) {
        let place = self.surfaces.get(&id).cloned();
        let pane = Pane::Surface(id);
        match place {
            Some(Place::Docked(docked)) => {
                self.folded_tabs.retain(|group| !group.contains(&pane));
                if !docked.put(&mut self.tree, pane.clone()) {
                    self.dock(pane);
                }
            }
            place => {
                if let Some(Place::Window(Some(rect))) = place {
                    self.placed.insert(pane.viewport(), rect);
                }
                self.open_window(Float::single(pane));
            }
        }
    }
}

impl Docked {
    /// The place of `tile`: the innermost container that has another pane a file can name.
    fn of(tiles: &Tiles<Pane>, tile: TileId) -> Self {
        let mut child = tile;
        while let Some(parent) = tiles.parent_of(child) {
            let Some(container) = tiles.get_container(parent) else {
                break;
            };
            let children = container.children_vec();
            let at = children.iter().position(|&id| id == child).unwrap_or(0);
            let before = identities(tiles, &children[..at]);
            let after = identities(tiles, &children[at + 1..]);
            if !before.is_empty() || !after.is_empty() {
                let (split, share) = match container {
                    Container::Linear(linear) => {
                        let part = linear.shares[child] / total(linear, &children);
                        (Some(linear.dir), part)
                    }
                    _ => (None, 1.0),
                };
                return Self {
                    split,
                    before,
                    after,
                    share,
                };
            }
            child = parent;
        }
        Self {
            split: None,
            before: vec![],
            after: vec![],
            share: 1.0,
        }
    }

    /// Returns false when none of the panes around it is in the tree any more.
    fn put(&self, tree: &mut Tree<Pane>, pane: Pane) -> bool {
        let find = |names: &[Value]| -> Vec<TileId> {
            let tile = |name| {
                let mut tiles = tree.tiles.iter();
                tiles.find_map(|(&id, tile)| match tile {
                    Tile::Pane(pane) => (identity(pane).as_ref() == Some(name)).then_some(id),
                    Tile::Container(_) => None,
                })
            };
            names.iter().filter_map(tile).collect()
        };
        let (before, after) = (find(&self.before), find(&self.after));
        let Some(&nearest) = before.last().or(after.first()) else {
            return false;
        };
        let child = tree.tiles.insert_pane(pane);
        match self.split {
            None => {
                let tabs = tabs_of(&tree.tiles, nearest);
                if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(tabs) {
                    let at = tabs.children.iter().position(|&id| id == nearest);
                    let at = at.map_or(tabs.children.len(), |at| {
                        at + usize::from(!before.is_empty())
                    });
                    tabs.children.insert(at, child);
                }
            }
            Some(dir) => {
                let tabs = tree.tiles.insert_tab_tile(vec![child]);
                self.split_in(tree, dir, tabs, [&before, &after], nearest);
            }
        }
        reveal(tree, child);
        true
    }

    /// Puts `tabs` in the split of direction `dir` that holds the panes around it, or makes
    /// that split again around them.
    fn split_in(
        &self,
        tree: &mut Tree<Pane>,
        dir: LinearDir,
        tabs: TileId,
        [before, after]: [&[TileId]; 2],
        nearest: TileId,
    ) {
        let share = self.share.clamp(0.01, 0.99);
        let tiles = &mut tree.tiles;
        let known: Vec<_> = before.iter().chain(after).copied().collect();
        let common = common_ancestor(tiles, &known);
        if let Some(Tile::Container(Container::Linear(linear))) = tiles.get(common)
            && linear.dir == dir
        {
            let holds = |panes: &[TileId], child: TileId| {
                panes.iter().any(|&pane| path(tiles, pane).contains(&child))
            };
            let children = &linear.children;
            let at = (children.iter().rposition(|&child| holds(before, child)))
                .map(|at| at + 1)
                .or_else(|| children.iter().position(|&child| holds(after, child)))
                .unwrap_or(children.len());
            let length = total(linear, children) * share / (1.0 - share);
            if let Some(Tile::Container(Container::Linear(linear))) = tiles.get_mut(common) {
                linear.children.insert(at, tabs);
                linear.shares.set_share(tabs, length);
            }
            return;
        }
        let beside = group(tiles, common, &known).unwrap_or_else(|| tabs_of(tiles, nearest));
        let parent = tiles.parent_of(beside);
        let children = if before.is_empty() {
            [tabs, beside]
        } else {
            [beside, tabs]
        };
        let mut linear = Linear::new(dir, children.to_vec());
        linear.shares.set_share(tabs, 2.0 * share);
        linear.shares.set_share(beside, 2.0 * (1.0 - share));
        let split = tiles.insert_container(linear);
        if let Some(Tile::Container(container)) = parent.and_then(|id| tiles.get_mut(id)) {
            let replaced = container.replace_child(beside, split);
            debug_assert!(replaced.is_some());
        } else {
            tree.root = Some(split);
        }
    }
}

/// The tile that holds the `known` panes and no other a file can name. egui_tiles merges a
/// split into the parent of the same direction once the split between them is gone, so some
/// neighbours in `common` are taken out into a split of their own again.
fn group(tiles: &mut Tiles<Pane>, common: TileId, known: &[TileId]) -> Option<TileId> {
    let whole = match tiles.get(common) {
        Some(Tile::Pane(_)) => tabs_of(tiles, common),
        _ => common,
    };
    let only_known =
        |tiles: &Tiles<Pane>, ids: &[TileId]| identities(tiles, ids).len() == known.len();
    if only_known(tiles, &[whole]) {
        return Some(whole);
    }
    let Some(Tile::Container(Container::Linear(linear))) = tiles.get(common) else {
        return None;
    };
    let paths: Vec<_> = known.iter().map(|&pane| path(tiles, pane)).collect();
    let held = |child: &TileId| paths.iter().any(|path| path.contains(child));
    let first = linear.children.iter().position(held)?;
    let last = linear.children.iter().rposition(held)?;
    let run = linear.children[first..=last].to_vec();
    if !only_known(tiles, &run) {
        return None;
    }
    let mut inner = Linear::new(linear.dir, run.clone());
    for &child in &run {
        inner.shares.set_share(child, linear.shares[child]);
    }
    let length = total(linear, &run);
    let inner = tiles.insert_container(inner);
    if let Some(Tile::Container(Container::Linear(linear))) = tiles.get_mut(common) {
        linear.children.splice(first..=last, [inner]);
        linear.shares.set_share(inner, length);
    }
    Some(inner)
}

fn total(linear: &Linear, children: &[TileId]) -> f32 {
    children.iter().map(|&child| linear.shares[child]).sum()
}

/// `tile` and its ancestors, from the root down.
fn path(tiles: &Tiles<Pane>, tile: TileId) -> Vec<TileId> {
    let mut path: Vec<_> =
        std::iter::successors(Some(tile), |&tile| tiles.parent_of(tile)).collect();
    path.reverse();
    path
}

/// The innermost tile holding every one of `panes`, which is not empty.
fn common_ancestor(tiles: &Tiles<Pane>, panes: &[TileId]) -> TileId {
    let mut common = path(tiles, panes[0]);
    for &pane in &panes[1..] {
        let path = path(tiles, pane);
        let same = common.iter().zip(&path).take_while(|(a, b)| a == b).count();
        common.truncate(same);
    }
    common.last().copied().unwrap_or(panes[0])
}

/// The places as the `KEY` line of the file; nothing without any.
pub(super) fn write(places: &Places) -> String {
    if places.is_empty() {
        return String::new();
    }
    let lines: String = (places.iter())
        .map(|(id, place)| format!("  {},\n", place.write(id)))
        .collect();
    format!("{KEY} = [\n{lines}]\n")
}

/// The places of the file; an entry that does not read is left out.
pub(super) fn read(value: &Value) -> Places {
    let entries = value.as_array().into_iter().flatten();
    entries
        .filter_map(|entry| {
            let entry = entry.as_table()?;
            Some((entry.get("surface")?.as_str()?.into(), Place::read(entry)?))
        })
        .collect()
}

const SPLITS: [(&str, Option<LinearDir>); 3] = [
    ("tabs", None),
    ("row", Some(LinearDir::Horizontal)),
    ("column", Some(LinearDir::Vertical)),
];

impl Place {
    fn write(&self, id: &str) -> Value {
        let mut entry = toml::Table::new();
        entry.insert("surface".into(), Value::String(id.into()));
        match self {
            Self::Window(rect) => {
                entry.insert("place".into(), "window".into());
                if let Some(rect) = rect {
                    let values = [rect.min.x, rect.min.y, rect.width(), rect.height()];
                    for (key, value) in ["x", "y", "width", "height"].into_iter().zip(values) {
                        entry.insert(key.into(), Value::Integer(value.round() as i64));
                    }
                }
            }
            Self::Docked(docked) => {
                let name = SPLITS.iter().find(|(_, split)| *split == docked.split);
                let name = name.map_or("tabs", |(name, _)| name);
                entry.insert("place".into(), name.into());
                entry.insert("before".into(), Value::Array(docked.before.clone()));
                entry.insert("after".into(), Value::Array(docked.after.clone()));
                if docked.split.is_some() {
                    let share = (f64::from(docked.share) * 10_000.0).round() / 10_000.0;
                    entry.insert("share".into(), Value::Float(share));
                }
            }
        }
        Value::Table(entry)
    }

    fn read(entry: &toml::Table) -> Option<Self> {
        let name = entry.get("place")?.as_str()?;
        if name == "window" {
            return Some(Self::Window(super::file::rect(entry).ok()?));
        }
        let (_, split) = *SPLITS.iter().find(|(split, _)| *split == name)?;
        let panes = |key: &str| Some(entry.get(key)?.as_array()?.clone());
        let share = match split {
            Some(_) => super::file::number(entry.get("share")?)?,
            None => 1.0,
        };
        Some(Self::Docked(Docked {
            split,
            before: panes("before")?,
            after: panes("after")?,
            share,
        }))
    }
}

#[cfg(test)]
#[path = "surface_place_tests.rs"]
mod tests;
