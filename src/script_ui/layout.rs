use super::{ExtensionRequest, extension_input, string};
use crate::i18n::{render, t};
use serde_json::Value;

/// The list of layouts a script asked to choose from.
#[derive(Clone, Copy)]
pub(crate) enum List {
    History,
    Presets,
}

pub(crate) struct Request {
    pub root: toml::Table,
    pub inputs: Vec<ExtensionRequest>,
}

impl Request {
    pub(super) fn parse(root: &Value, enabled: &[String]) -> Result<Self, String> {
        let mut root = root.clone();
        let mut inputs = Vec::new();
        take_inputs(&mut root, enabled, &mut inputs)?;
        let root = toml::Table::try_from(root).map_err(|error| error.to_string())?;
        Ok(Self { root, inputs })
    }
}

fn take_inputs(
    node: &mut Value,
    enabled: &[String],
    inputs: &mut Vec<ExtensionRequest>,
) -> Result<(), String> {
    if let Some(view) = node["view"].as_str()
        && crate::extension::split(view).is_some()
        && !enabled.iter().any(|name| name == view)
    {
        let label = crate::extension::settings_label(view);
        return Err(render("ui_extension_disabled", &[("view", label.into())]));
    }
    let object = node.as_object_mut().ok_or_else(|| t("layout_node"))?;
    if let Some(input) = object.remove("input") {
        let view = string(node, "view")?;
        let instance = string(node, "instance")?;
        let input = extension_input(&view, &input)?;
        inputs.push(ExtensionRequest {
            view,
            instance,
            input,
        });
    }
    for key in ["row", "column", "tabs", "grid"] {
        if let Some(children) = node.get_mut(key).and_then(Value::as_array_mut) {
            for child in children {
                take_inputs(child, enabled, inputs)?;
            }
        }
    }
    Ok(())
}
