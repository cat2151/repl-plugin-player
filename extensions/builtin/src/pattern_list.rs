//! Pattern list: one row per track with its patterns, each drawn with its notes in its
//! track's color. `+` makes a pattern holding one C4 on the row's track; a click on a pattern
//! auditions it, and a drag carries it to the Song pane. The buttons under the rows make
//! containers: tracks holding an instrument; `×` removes an empty one.
//! The looping pattern is drawn selected, and a line shows where the playhead is in each
//! sounding pattern. A click on a pattern also gives the pane focus, where the keys audition
//! the pattern before or after the looping one and hand the focus to the Song ([`keys`]).
use eframe::egui;
use repl_extension_api::{
    pattern_song::{Action, ContainerKind, PatternSongPane},
    Frame,
};

/// The payload of a pattern dragged to the Song pane, which this DLL also draws.
pub struct PatternDrag(pub u64);

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.pattern_song else {
        blank(ui);
        return;
    };
    keys(ui, pane);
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
                if pane.removable.contains(&track.track_id) && ui.button("×").clicked() {
                    push(
                        pane,
                        Action::RemoveContainer {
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
                        ui.memory_mut(|memory| memory.request_focus(pane.focus));
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            for (label, kind) in [
                ("+ Init Saw", ContainerKind::InitSaw),
                ("+ Drum kit", ContainerKind::DrumKit),
            ] {
                if ui.button(label).clicked() {
                    push(pane, Action::CreateContainer(kind));
                }
            }
        });
    });
}

/// Keeps the pane's focus alive and sends the actions of this frame's keys: `next` and `prev`
/// audition the pattern after or before the looping one in the order drawn, the first while
/// none loops, and stop at the ends; `song` gives the Song focus. While the pane has focus,
/// the vertical arrow keys stay with it.
fn keys(ui: &mut egui::Ui, pane: &PatternSongPane) {
    ui.interact(ui.max_rect(), pane.focus, egui::Sense::FOCUSABLE);
    if ui.memory(|memory| memory.has_focus(pane.focus)) {
        let filter = egui::EventFilter {
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(pane.focus, filter));
    }
    let drawn: Vec<u64> = (pane.tracks.iter())
        .flat_map(|t| (pane.patterns.iter()).filter(move |p| p.track_id == t.track_id))
        .map(|p| p.id)
        .collect();
    let last = drawn.len().saturating_sub(1);
    let mut at = pane
        .auditioning
        .and_then(|a| drawn.iter().position(|&id| id == a));
    for key in pane.keys {
        let to = match (*key, at) {
            ("song", _) => {
                push(pane, Action::FocusSong);
                continue;
            }
            ("next", Some(i)) => (i + 1).min(last),
            ("prev", Some(i)) => i.saturating_sub(1),
            ("next" | "prev", None) if !drawn.is_empty() => 0,
            _ => continue,
        };
        if at != Some(to) {
            push(pane, Action::Audition(drawn[to]));
            at = Some(to);
        }
    }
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
