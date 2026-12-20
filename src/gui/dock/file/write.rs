//! Serialize the dock tree and the geometry of its windows as TOML.
use super::{Layout, Pane, VIEWS};
use eframe::egui;
use egui_tiles::{Container, LinearDir, Tile, TileId, Tiles};

pub(in crate::gui::dock) fn view_name(pane: &Pane) -> Option<&str> {
    match pane {
        Pane::Extension(name) | Pane::ExtensionInstance { name, .. } => Some(name),
        _ => VIEWS.iter().find(|(_, p)| p == pane).map(|(name, _)| *name),
    }
}

/// The layout as the file's text; `[main]` is the main window, which only
/// `layout-auto.toml` has (`config.toml` has it in `[window]`).
pub(in crate::gui::dock) fn write(layout: &Layout) -> String {
    let fixed = VIEWS.iter().map(|(name, _)| *name);
    let views: Vec<_> = fixed
        .chain(layout.extensions.iter().map(String::as_str))
        .collect();
    let mut text = format!("# view: {}\n", views.join(", "));
    if let Some(inputs) = &layout.inputs {
        text += &super::super::pane_inputs::write_layout(inputs);
    }
    let main = layout
        .seen
        .get(&egui::ViewportId::ROOT)
        .copied()
        .or_else(|| {
            let [x, y] = layout.main.position?;
            let [width, height] = layout.main.size;
            Some(egui::Rect::from_min_size(
                egui::pos2(x, y),
                egui::vec2(width, height),
            ))
        });
    if let Some(rect) = main {
        text += &format!("\n[main]\n{}", place(rect));
    }
    let tiles = &layout.tree.tiles;
    if let Some(root) = layout.tree.root.and_then(|root| node(tiles, root, false)) {
        text += &format!(
            "
[root]
{root}
"
        );
    }
    for float in &layout.floating {
        let tiles = &float.tree.tiles;
        let Some(body) = float.tree.root.and_then(|root| node(tiles, root, false)) else {
            continue;
        };
        text += &format!(
            "
[[window]]
{body}
"
        );
        if let Some(placement) = layout.monitor.get(&float.id) {
            text += &placement.write();
        } else if let Some(rect) = layout.seen.get(&float.id).or(layout.placed.get(&float.id)) {
            text += &place(*rect);
        }
    }
    text
}

fn place(rect: egui::Rect) -> String {
    format!(
        "x = {}
y = {}
width = {}
height = {}
",
        rect.min.x.round(),
        rect.min.y.round(),
        rect.width().round(),
        rect.height().round()
    )
}

/// One tile as the keys of a table (`view = ...`, `row = [...]`); tabs of one pane are
/// written as the pane.
fn node(tiles: &Tiles<Pane>, id: TileId, inline: bool) -> Option<String> {
    let entry = |child: TileId, extra: String| {
        node(tiles, child, true).map(|body| format!("{{ {extra}{body} }}"))
    };
    Some(match tiles.get(id)? {
        Tile::Pane(pane) => {
            let view = toml::Value::String(view_name(pane)?.into());
            match pane {
                Pane::ExtensionInstance { id, .. } => {
                    let separator = if inline { ", " } else { "\n" };
                    format!(
                        "view = {view}{separator}instance = {}",
                        toml::Value::String(id.clone())
                    )
                }
                _ => format!("view = {view}"),
            }
        }
        Tile::Container(Container::Tabs(tabs)) => {
            let shown: Vec<_> = (tabs.children.iter())
                .filter(|&&child| node(tiles, child, true).is_some())
                .copied()
                .collect();
            if let [only] = shown[..] {
                return node(tiles, only, inline);
            }
            let children: Vec<_> = (shown.iter())
                .filter_map(|&child| {
                    let active = tabs.active == Some(child);
                    entry(child, if active { "active = true, " } else { "" }.into())
                })
                .collect();
            if children.is_empty() {
                return None;
            }
            format!("tabs = {}", list(&children))
        }
        Tile::Container(Container::Linear(linear)) => {
            let (key, share) = match linear.dir {
                LinearDir::Horizontal => ("row", "width"),
                LinearDir::Vertical => ("column", "height"),
            };
            let children: Vec<_> = (linear.children.iter())
                .filter_map(|&child| {
                    // Two digits would move a border by up to 5 pixels on a full HD screen.
                    let value = f64::from(linear.shares[child]);
                    let value = (value * 10_000.0).round() / 10_000.0;
                    entry(child, format!("{share} = {value}, "))
                })
                .collect();
            if children.is_empty() {
                return None;
            }
            format!("{key} = {}", list(&children))
        }
        Tile::Container(Container::Grid(grid)) => {
            let children: Vec<_> = (grid.children())
                .filter_map(|&child| entry(child, String::new()))
                .collect();
            if children.is_empty() {
                return None;
            }
            format!("grid = {}", list(&children))
        }
    })
}

fn list(children: &[String]) -> String {
    let lines: Vec<_> = children
        .iter()
        .map(|child| format!("  {},\n", child.replace('\n', "\n  ")))
        .collect();
    format!("[\n{}]", lines.concat())
}
