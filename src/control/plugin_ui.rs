//! The plug-in editors the host has open, once their containers are left to the panes.
use super::Control;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginUi {
    #[serde(rename = "instanceId")]
    pub instance: i32,
    pub title: String,
    /// Which `showUI` of the run it was; asked for again, an open editor gets a new one.
    pub show_serial: i64,
    /// The container, its parent window.
    #[serde(deserialize_with = "decimal")]
    pub hwnd: isize,
    /// Physical pixels.
    pub width: i32,
    pub height: i32,
}

fn decimal<'de, D: serde::Deserializer<'de>>(source: D) -> Result<isize, D::Error> {
    let text = String::deserialize(source)?;
    text.parse().map_err(serde::de::Error::custom)
}

impl Control {
    /// From here on `showUI` opens no window of its own: whoever reads `plugin_uis` gives
    /// each editor a place.
    pub fn dock_plugin_uis(&mut self) -> Result<(), String> {
        self.host.call(json!({"command":"plugin-ui-dock"}))?;
        self.plugin_uis = Some(vec![]);
        Ok(())
    }

    /// The open editors at the last poll; `None` while each has a window of its own.
    pub fn plugin_uis(&self) -> Option<&[PluginUi]> {
        self.plugin_uis.as_deref()
    }

    pub fn hide_plugin_ui(&mut self, instance: i32) -> Result<(), String> {
        let code = format!("uapmd.instance({instance}).hideUI()");
        self.eval(&code, "plug-in UI pane closed").map(|_| ())
    }

    pub(super) fn read_plugin_uis(&mut self, state: &Value) -> Result<(), String> {
        if let Some(uis) = &mut self.plugin_uis {
            *uis = Vec::deserialize(&state["pluginUis"]).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
