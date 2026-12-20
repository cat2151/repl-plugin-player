//! Where a frame leaves room for the plug-in editors. No window handle is touched here.
use super::PluginUis;
use eframe::egui::{self, Rect};

/// The room a pane had for its editor in the frame, in points of its window.
pub(in crate::gui::dock) struct Room {
    pub instance: i32,
    pub window: egui::ViewportId,
    /// The part of the pane that shows the editor.
    pub visible: Rect,
    /// Where the editor's top left is; scrolled, it lies outside `visible`.
    pub origin: egui::Pos2,
    layer: egui::LayerId,
}

/// Physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gui::dock) struct Shown {
    /// The editor's top left in the client area of its window.
    pub at: [i32; 2],
    /// The part to show, as left, top, right and bottom within the editor.
    pub clip: [i32; 4],
}

/// What egui draws above the panes of a window. A native child window covers all of it,
/// so the editors give way.
pub(in crate::gui::dock) struct Covers {
    /// A dialog is open or a tab is dragged: it concerns the whole window.
    everything: bool,
    areas: Vec<(egui::LayerId, Rect)>,
}

impl Covers {
    pub fn read(ctx: &egui::Context, dragging: bool) -> Self {
        ctx.memory(|memory| Self {
            everything: dragging || memory.top_modal_layer().is_some(),
            areas: (memory.areas().visible_layer_ids().into_iter())
                .filter(|layer| layer.order != egui::Order::Background)
                .filter_map(|layer| Some((layer, memory.area_rect(layer.id)?)))
                .collect(),
        })
    }

    fn hide(&self, room: &Room) -> bool {
        let over =
            |(layer, rect): &(_, Rect)| *layer != room.layer && rect.intersects(room.visible);
        self.everything || self.areas.iter().any(over)
    }
}

/// The place of an editor of `size` pixels in its room; `None` hides it.
pub(in crate::gui::dock) fn shown(
    room: &Room,
    size: [i32; 2],
    pixels_per_point: f32,
    covers: &Covers,
) -> Option<Shown> {
    if covers.hide(room) {
        return None;
    }
    let pixels = |point: egui::Pos2| {
        let point = point.to_vec2() * pixels_per_point;
        [point.x.round() as i32, point.y.round() as i32]
    };
    let at = pixels(room.origin);
    let (min, max) = (pixels(room.visible.min), pixels(room.visible.max));
    let within = |edge: [i32; 2], axis: usize| (edge[axis] - at[axis]).clamp(0, size[axis]);
    let clip = [
        within(min, 0),
        within(min, 1),
        within(max, 0),
        within(max, 1),
    ];
    (clip[0] < clip[2] && clip[1] < clip[3]).then_some(Shown { at, clip })
}

impl PluginUis {
    /// The contents of a pane: room for the editor, with bars when the pane is smaller.
    pub(in crate::gui::dock) fn contents(
        &mut self,
        ui: &mut egui::Ui,
        instance: i32,
        window: egui::ViewportId,
    ) {
        let Some(editor) = self.open.iter().find(|ui| ui.instance == instance) else {
            return;
        };
        let size = egui::vec2(editor.width as f32, editor.height as f32) / ui.pixels_per_point();
        // Floating bars would lie below the editor.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        let output = egui::ScrollArea::both()
            .id_salt(("plugin_ui", instance))
            .auto_shrink(false)
            .show(ui, |ui| ui.allocate_space(size).1.min);
        self.rooms.push(Room {
            instance,
            window,
            visible: output.inner_rect.intersect(ui.clip_rect()),
            origin: output.inner,
            layer: ui.layer_id(),
        });
    }
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
