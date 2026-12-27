//! `layout-presets.toml`: named layouts in the form of `layout-auto.toml`. One that does
//! not read stays in the list with its error, so the others can still be chosen.
use super::{Layout, file, persist};
use crate::resources::Source;

const FILE: &str = "layout-presets.toml";
static SOURCE: Source = Source::new(FILE, include_str!("../../../../layout-presets.toml"));

pub(in crate::gui) struct Preset {
    pub(super) name: String,
    layout: Result<toml::Table, String>,
}

impl Preset {
    /// The layout with the `enabled` extensions and those only the preset has.
    pub(super) fn read(&self, enabled: &[String]) -> Result<Layout, String> {
        self.layout
            .clone()
            .and_then(|layout| {
                let mut extensions = enabled.to_vec();
                for tree in ["root", "window"].iter().filter_map(|key| layout.get(*key)) {
                    add_extensions(tree, &mut extensions);
                }
                file::read_snapshot(layout, &extensions)
            })
            .and_then(persist::resolve)
            .map_err(|error| format!("{}: {error}", self.name))
    }
}

/// Adds the extension views of `tree` that `extensions` lacks.
fn add_extensions(tree: &toml::Value, extensions: &mut Vec<String>) {
    match tree {
        toml::Value::Table(table) => {
            if let Some(toml::Value::String(view)) = table.get("view")
                && !extensions.contains(view)
                && file::has_dll(view)
            {
                extensions.push(view.clone());
            }
            (table.values()).for_each(|child| add_extensions(child, extensions));
        }
        toml::Value::Array(items) => {
            (items.iter()).for_each(|item| add_extensions(item, extensions));
        }
        _ => {}
    }
}

pub(in crate::gui) fn load() -> Result<Vec<Preset>, String> {
    SOURCE.text().and_then(parse)
}

pub(super) fn parse(text: &str) -> Result<Vec<Preset>, String> {
    let error = |error: String| format!("{FILE}: {error}");
    let unexpected = |key: &str| crate::i18n::render("layout_key", &[("key", key.into())]);
    let root: toml::Table = toml::from_str(text).map_err(|e| error(e.to_string()))?;
    let mut presets = vec![];
    for (key, value) in root {
        match (key.as_str(), value) {
            ("preset", toml::Value::Array(items)) => presets = items,
            _ => return Err(error(unexpected(&key))),
        }
    }
    let read = |(index, preset)| {
        let toml::Value::Table(mut layout) = preset else {
            return Err(error(unexpected("preset")));
        };
        Ok(match layout.remove("name") {
            Some(toml::Value::String(name)) if !name.trim().is_empty() => Preset {
                name,
                layout: Ok(layout),
            },
            _ => Preset {
                name: format!("#{}", index + 1),
                layout: Err(crate::i18n::t("layout_preset_name").into()),
            },
        })
    };
    presets.into_iter().enumerate().map(read).collect()
}
