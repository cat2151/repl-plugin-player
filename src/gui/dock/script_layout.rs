use super::{Editor, Layout, file, persist};
use crate::{i18n::t, script_ui};
use eframe::egui;
use egui_tiles::{Container, Tile};

impl Editor {
    pub(super) fn replace_requested_layout(&mut self, layout: &mut Layout) {
        let Some(request) = script_ui::take_layout_request() else {
            return;
        };
        let result = (|| {
            let auto = self
                .layout_file
                .as_ref()
                .ok_or_else(|| t("m064"))?
                .is_auto();
            let mut next = requested_layout(layout, request.root)?;
            let original_inputs = self.input_selections();
            if auto {
                layout.inputs = Some(self.input_places(layout));
            }
            self.apply_extension_inputs(
                request
                    .inputs
                    .into_iter()
                    .filter_map(|request| Some((request.view, request.instance, request.input?))),
            );
            self.follow_input_places();
            next.inputs = if auto {
                Some(self.input_places(&next))
            } else {
                layout.inputs.clone()
            };
            let source = self.layout_file.as_mut().expect("checked above");
            if let Err(error) = source.confirm_script_change(layout, &next) {
                self.restore_input_selections(original_inputs);
                return Err(error);
            }
            apply(layout, next);
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            self.error(t("stage_script"), error.clone());
            script_ui::queue_dialog(script_ui::Dialog {
                title: t("stage_script").into(),
                text: error,
            });
        }
    }
}

fn requested_layout(layout: &Layout, root: toml::Table) -> Result<Layout, String> {
    let table = toml::Table::from_iter([("root".into(), toml::Value::Table(root))]);
    let mut next = file::read_table(&table, &layout.extensions)?;
    next.main = layout.main;
    next.surfaces = layout.surfaces.clone();
    let root = egui::ViewportId::ROOT;
    next.seen
        .extend(layout.seen.get(&root).map(|&rect| (root, rect)));
    Ok(next)
}

fn apply(layout: &mut Layout, next: Layout) {
    // Reattached script tabs can activate themselves. Keep the requested tab selected.
    let target = next.target();
    let active = target.and_then(|id| match next.tree.tiles.get(id) {
        Some(Tile::Container(Container::Tabs(tabs))) => tabs.active,
        _ => None,
    });
    persist::apply(layout, next);
    if let (Some(active), Some(Tile::Container(Container::Tabs(tabs)))) =
        (active, target.and_then(|id| layout.tree.tiles.get_mut(id)))
    {
        tabs.set_active(active);
    }
}

#[cfg(test)]
#[path = "script_layout_tests.rs"]
mod tests;
