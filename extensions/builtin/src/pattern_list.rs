//! Pattern list: one row per track with its patterns, each drawn with its notes in its
//! track's color. `+` makes a pattern holding one C4 on the row's track; a click on a pattern
//! auditions it, and a drag carries it to the Song pane.
//! The looping pattern is drawn selected, and a line shows where the playhead is in each
//! sounding pattern.
use eframe::egui;
use repl_extension_api::{
    pattern_song::{Action, PatternSongPane},
    Frame,
};

/// The payload of a pattern dragged to the Song pane, which this DLL also draws.
pub struct PatternDrag(pub u64);

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.pattern_song else {
        blank(ui);
        return;
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        for track in pane.tracks {
            ui.horizontal_wrapped(|ui| {
                ui.label(&track.label);
                if ui.button("+").clicked() {
                    push(
                        pane,
                        Action::Create {
                            track_id: track.track_id.clone(),
                        },
                    );
                }
                let own = pane
                    .patterns
                    .iter()
                    .filter(|p| p.track_id == track.track_id);
                for pattern in own {
                    let selected = pane.auditioning == Some(pattern.id);
                    let size =
                        crate::pattern_card::MEASURE * egui::vec2(pattern.measures as f32, 1.0);
                    // One widget takes both, so the click still auditions (`dnd_drag_source`
                    // lays a drag-only widget over the card, which takes its clicks).
                    let (rect, response) =
                        ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                    let shown = (0, pattern.measures);
                    crate::pattern_card::paint(ui, rect, pane.tracks, pattern, shown, selected);
                    response.dnd_set_drag_payload(PatternDrag(pattern.id));
                    if let Some(at) = pattern.playing {
                        let rect = response.rect;
                        playing_line(ui, rect.left() + at * rect.width(), rect.y_range());
                    }
                    if response.dragged() {
                        carried(ui, &pattern.name);
                    }
                    if response.clicked() {
                        push(pane, Action::Audition(pattern.id));
                    }
                }
            });
        }
    });
}

/// The dragged pattern's name at the pointer, above every pane.
fn carried(ui: &egui::Ui, name: &str) {
    let Some(at) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let layer = egui::LayerId::new(
        egui::Order::Tooltip,
        ui.make_persistent_id("pattern-carried"),
    );
    ui.ctx().layer_painter(layer).text(
        at,
        egui::Align2::LEFT_BOTTOM,
        name,
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().strong_text_color(),
    );
}

/// The playhead's line, as the step sequencer draws it.
pub fn playing_line(ui: &egui::Ui, x: f32, y: egui::Rangef) {
    let stroke = egui::Stroke::new(2.0, crate::step_sequencer::ORANGE);
    ui.painter().vline(x, y, stroke);
}

/// The pane without the app's patterns.
pub fn blank(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
}

pub fn push(pane: &PatternSongPane, action: Action) {
    let mut actions = pane.actions.take();
    actions.push(action);
    pane.actions.set(actions);
}
