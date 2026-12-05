//! Song: lanes as rows, measures as columns, a placed pattern drawn as in the Pattern list. A
//! pattern dropped from the Pattern list on a cell is placed there; a placement dragged from
//! any of its measures to a cell starts there instead, on that lane. A right click on a placed
//! cell, or a drop of a placement on the trash below the lanes, takes it out; a pattern dropped
//! on the trash is deleted with every placement of it. Above the lane names,
//! `▶` plays the Song and `+` adds a lane. A line moves through the measures as the Song
//! plays, and through the auditioned pattern where it is placed.
use crate::{
    pattern_card,
    pattern_list::{blank, playing_line, push, PatternDrag},
};
use eframe::egui;
use repl_extension_api::{
    pattern_song::{Action, PatternSongPane, PlacementEntry},
    Frame,
};

/// Measures drawn past the last placement, and at least this many in all.
const SPARE_MEASURES: u32 = 8;
/// The room around a measure's card, as a drop target's frame.
const MARGIN: f32 = 2.0;
const TRASH: egui::Vec2 = egui::vec2(22.0, 18.0);

/// The payload of a placement dragged in the Song pane.
pub struct PlacementDrag(pub u64);

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.pattern_song else {
        blank(ui);
        return;
    };
    let end = (pane.placements.iter())
        .map(|p| p.measure + p.measures)
        .max()
        .unwrap_or(1);
    let measures = (end - 1).max(SPARE_MEASURES);
    // The trash stays at the pane's bottom left when the lanes scroll, small and dim so it
    // does not draw the eye before a drag.
    let mut action = None;
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        action = trash(ui);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            lanes(ui, pane, measures);
        });
    });
    if let Some(action) = action {
        push(pane, action);
    }
}

fn lanes(ui: &mut egui::Ui, pane: &PatternSongPane, measures: u32) {
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("song-grid")
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("▶").clicked() {
                        push(pane, Action::PlaySong);
                    }
                    if ui.button("+").clicked() {
                        push(pane, Action::AddLane);
                    }
                });
                for measure in 1..=measures {
                    ui.label(measure.to_string());
                }
                ui.end_row();
                for lane in pane.lanes {
                    ui.label(&lane.name);
                    for measure in 1..=measures {
                        let covering = (pane.placements.iter()).find(|p| {
                            p.lane == lane.id
                                && (p.measure..p.measure + p.measures).contains(&measure)
                        });
                        // How far the playhead is through this measure: the Song's, or the
                        // auditioned pattern's where it is placed.
                        let auditioned = covering
                            .filter(|p| pane.auditioning == Some(p.pattern))
                            .and_then(|p| {
                                let entry = pane.patterns.iter().find(|e| e.id == p.pattern)?;
                                let through = entry.playing? * p.measures as f32;
                                Some(through - (measure - p.measure) as f32)
                            });
                        let playing = (pane.playing_at.map(|at| at - (measure - 1) as f32))
                            .or(auditioned)
                            .filter(|at| (0.0..1.0).contains(at));
                        if let Some(action) = cell(ui, pane, lane.id, measure, covering, playing) {
                            push(pane, action);
                        }
                    }
                    ui.end_row();
                }
            });
    });
}

/// Where a dragged placement or pattern is thrown away.
fn trash(ui: &mut egui::Ui) -> Option<Action> {
    let (rect, response) = ui.allocate_exact_size(TRASH, egui::Sense::hover());
    let placement = response.dnd_hover_payload::<PlacementDrag>().is_some();
    let pattern = response.dnd_hover_payload::<PatternDrag>().is_some();
    let target = placement || pattern;
    let v = ui.visuals();
    (ui.painter()).rect(
        rect,
        3.0,
        v.faint_bg_color,
        frame_stroke(v, target),
        egui::StrokeKind::Inside,
    );
    let color = if target {
        v.text_color()
    } else {
        v.weak_text_color().gamma_multiply(0.6)
    };
    (ui.painter()).text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "🗑",
        egui::FontId::proportional(rect.height() * 0.8),
        color,
    );
    // Taking a payload clears it whatever its type, so ask first.
    if placement {
        let dropped = response.dnd_release_payload::<PlacementDrag>()?;
        Some(Action::Remove(dropped.0))
    } else if pattern {
        let dropped = response.dnd_release_payload::<PatternDrag>()?;
        Some(Action::DeletePattern(dropped.0))
    } else {
        None
    }
}

/// A drop target's frame, strong while something droppable is over it.
fn frame_stroke(v: &egui::Visuals, target: bool) -> egui::Stroke {
    if target {
        egui::Stroke::new(2.0, v.selection.stroke.color)
    } else {
        egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color)
    }
}

/// One measure of a lane: a drop target, with its part of the covering placement's pattern,
/// from which the placement is dragged.
fn cell(
    ui: &mut egui::Ui,
    pane: &PatternSongPane,
    lane: u64,
    measure: u32,
    covering: Option<&PlacementEntry>,
    playing: Option<f32>,
) -> Option<Action> {
    let size = pattern_card::MEASURE + egui::Vec2::splat(2.0 * MARGIN);
    let (outer, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let rect = outer.shrink(MARGIN);
    let placed = covering.and_then(|p| {
        let pattern = pane.patterns.iter().find(|e| e.id == p.pattern)?;
        Some((p, pattern))
    });
    if let Some((placement, pattern)) = placed {
        let k = measure - placement.measure;
        pattern_card::paint(ui, rect, pane.tracks, pattern, (k, k + 1), false);
    } else {
        let v = ui.visuals();
        let stroke = egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color);
        (ui.painter()).rect(
            rect,
            3.0,
            v.faint_bg_color,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    if let Some(placement) = covering {
        response.dnd_set_drag_payload(PlacementDrag(placement.id));
    }
    let moving = response.dnd_hover_payload::<PlacementDrag>().is_some();
    let placing = response.dnd_hover_payload::<PatternDrag>().is_some();
    if moving || placing {
        let stroke = frame_stroke(ui.visuals(), true);
        (ui.painter()).rect_stroke(outer, 3.0, stroke, egui::StrokeKind::Inside);
    }
    if let Some(at) = playing {
        playing_line(ui, outer.left() + at * outer.width(), outer.y_range());
    }
    // Taking a payload clears it whatever its type, so ask first.
    if moving {
        let dropped = response.dnd_release_payload::<PlacementDrag>()?;
        return Some(Action::Move {
            placement: dropped.0,
            lane,
            measure,
        });
    }
    if let Some(dropped) = response.dnd_release_payload::<PatternDrag>() {
        return Some(Action::Place {
            pattern: dropped.0,
            lane,
            measure,
        });
    }
    let placement = covering?;
    response
        .secondary_clicked()
        .then_some(Action::Remove(placement.id))
}
