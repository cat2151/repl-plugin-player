//! Only the working auto layout carries folds and the places of surfaces. History uses the ordinary layout writer.
use super::{Pane, geometry};
use crate::gui::dock::{Layout, file, surface_place};
use toml::Value;

pub(in crate::gui::dock) const KEY: &str = "folded_tabs";

pub(in crate::gui::dock) fn read(text: &str, extensions: &[String]) -> Result<Layout, String> {
    let mut table: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let saved = table.remove(KEY);
    let surfaces = table.remove(surface_place::KEY);
    let mut layout = file::read_snapshot(table, extensions)?;
    if let Some(Value::Array(saved)) = saved {
        layout.folded_tabs = groups(&layout)
            .filter_map(|(members, identity)| saved.contains(&identity).then_some(members))
            .collect();
    }
    if let Some(surfaces) = surfaces {
        layout.surfaces = surface_place::read(&surfaces);
    }
    Ok(layout)
}

pub(in crate::gui::dock) fn write(layout: &Layout) -> String {
    let text = surface_place::write(&layout.surfaces) + &file::write(layout);
    if layout.folded_tabs.is_empty() {
        return text;
    }
    let folded: Vec<_> = groups(layout)
        .filter_map(|(members, identity)| layout.folded_tabs.contains(&members).then_some(identity))
        .collect();
    if folded.is_empty() {
        return text;
    }
    let folded = Value::Array(folded);
    format!("{KEY} = {folded}\n{text}")
}

fn groups(layout: &Layout) -> impl Iterator<Item = (Vec<Pane>, Value)> + '_ {
    std::iter::once(&layout.tree)
        .chain(layout.floating.iter().map(|float| &float.tree))
        .flat_map(|tree| {
            let groups = geometry::groups(tree);
            let foldable = groups.len() > 1;
            groups.into_iter().filter_map(move |group| {
                if !foldable {
                    return None;
                }
                let identity = group
                    .members
                    .iter()
                    .map(pane_identity)
                    .collect::<Option<_>>()?;
                Some((group.members, Value::Array(identity)))
            })
        })
}

pub(in crate::gui::dock) fn pane_identity(pane: &Pane) -> Option<Value> {
    let mut id = toml::Table::new();
    id.insert("view".into(), Value::String(file::view_name(pane)?.into()));
    if let Pane::ExtensionInstance { id: instance, .. } = pane {
        id.insert("instance".into(), Value::String(instance.clone()));
    }
    Some(Value::Table(id))
}
