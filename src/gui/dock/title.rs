//! Tab and window titles. An extension pane's names the input it reads, so a pane a
//! script named for one song shows what it reads in the song played now.
use super::{Layout, Pane, Window};
use crate::gui::Editor;
use std::collections::HashMap;

/// The name of the input each extension pane reads and the title of each plug-in editor.
pub(in crate::gui) type Labels = HashMap<Pane, String>;

impl Pane {
    /// The tab and window title; a script window's comes from its definition, an
    /// extension's names the input it reads, by pane in `labels`.
    pub(super) fn title(&self, windows: &[Window], labels: &Labels) -> String {
        match self {
            Pane::Surface(id) => return crate::screen_text::mask(id).into_owned(),
            Pane::Editor => "JavaScript",
            Pane::Main => crate::i18n::t("m001"),
            Pane::Timeline => crate::i18n::t("m002"),
            Pane::Console => "Console",
            Pane::Extension(_) | Pane::ExtensionInstance { .. } => {
                let (name, _) = self.extension().unwrap();
                let title = crate::extension::title(name);
                return match labels.get(self) {
                    Some(label) => format!("{title} · {label}"),
                    None => title.into(),
                };
            }
            Pane::PluginUi(_) => return labels.get(self).cloned().unwrap_or_default(),
            Pane::Scope => crate::i18n::t("pane_scope"),
            Pane::Log => crate::i18n::t("m008"),
            Pane::Reference => crate::i18n::t("pane_reference"),
            Pane::Script(id) => {
                let title = (windows.iter().find(|window| &window.id == id))
                    .map_or(id, |window| &window.title);
                return crate::screen_text::mask(title).into_owned();
            }
        }
        .into()
    }
}

impl Editor {
    /// The names only the engine knows: of the input each extension pane in `layout` reads
    /// and of the open plug-in editors.
    pub(super) fn labels(&self, layout: &Layout) -> Labels {
        let inputs = (layout.extension_instances().into_iter()).filter_map(|(name, id)| {
            let name = name.to_owned();
            let id = id.map(str::to_owned);
            let label = self.pane_label(&(name.clone(), id.clone()))?;
            let pane = match id {
                Some(id) => Pane::ExtensionInstance { name, id },
                None => Pane::Extension(name),
            };
            Some((pane, label))
        });
        let editors = (self.plugin_uis.instances())
            .filter_map(|id| Some((Pane::PluginUi(id), self.plugin_uis.title(id)?)));
        inputs.chain(editors).collect()
    }
}
