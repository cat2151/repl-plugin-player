//! Song: lanes as rows, measures as columns, a placement drawn as one frame across its measures
//! ([`block`]). A
//! pattern dropped from the Pattern list on a cell is placed there; a placement dragged from
//! any of its measures to a cell starts there instead, on that lane. A left click on a placed
//! cell plays the Song from that measure and shows its pattern there in every Event List. A
//! right click on a placed cell comments its placement out, drawn faint and not played, or
//! back in. A placement dropped on the trash below the lanes is taken out; a pattern dropped
//! on the trash is deleted with every placement of it; why a place, move or removal failed is
//! shown right of the trash. Above the lane names, `▶` plays the Song, `■` in its place
//! while the Song plays stops it, and `+` adds a lane. The measure numbers are the A-B
//! repeat's band ([`repeat`]). A line moves through the measures as the Song plays, and through the
//! auditioned pattern where it is placed. A click on a cell also puts the cursor there and
//! gives the pane focus, where the keys move the cursor and act on its cell ([`cursor`]).
mod block;
mod cursor;
mod repeat;

use crate::{
    pattern_card,
    pattern_list::{blank, playing_line, push, PatternDrag},
};
use block::Block;
use eframe::egui;
use repeat::Band;
use repl_extension_api::{
    pattern_song::{Action, PatternSongPane, PlacementEntry},
    Frame,
};

/// Measures drawn past the last placement, and at least this many in all.
const SPARE_MEASURES: u32 = 8;
/// How opaque a commented-out placement is drawn, as cat-smf-editor draws one.
const COMMENTED_OUT: f32 = 0.3;
/// The room around a measure's card, as a drop target's frame.
const MARGIN: f32 = 2.0;
const TRASH: egui::Vec2 = egui::vec2(22.0, 18.0);
/// The cursor's frame, as the event list's cursor.
const CURSOR: egui::Stroke = egui::Stroke {
    width: 2.0,
    color: egui::Color32::LIGHT_BLUE,
};

/// The payload of a placement dragged in the Song pane.
pub struct PlacementDrag(pub u64);

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.pattern_song else {
        blank(ui);
        return;
    };
    let (cursor, keyed) = cursor::keys(ui, pane, ui.max_rect());
    for action in keyed {
        push(pane, action);
    }
    let end = (pane.placements.iter())
        .map(|p| p.measure + p.measures)
        .max()
        .unwrap_or(1);
    let repeated = pane.repeat.map_or(0, |(_, b)| b);
    let measures = (end - 1)
        .max(SPARE_MEASURES)
        .max(cursor.cell.measure)
        .max(repeated);
    // The trash stays at the pane's bottom left when the lanes scroll, small and dim so it
    // does not draw the eye before a drag.
    let mut action = None;
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.horizontal(|ui| {
            action = trash(ui);
            if let Some(error) = pane.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            lanes(ui, pane, measures, &cursor);
        });
    });
    if let Some(action) = action {
        push(pane, action);
    }
}

fn lanes(ui: &mut egui::Ui, pane: &PatternSongPane, measures: u32, cursor: &cursor::Cursor) {
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("song-grid")
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if pane.playing_at.is_some() {
                        if ui.button("■").clicked() {
                            push(pane, Action::StopSong);
                        }
                    } else if ui.button("▶").clicked() {
                        push(
                            pane,
                            Action::PlaySong {
                                measure: pane.repeat.map_or(1, |(a, _)| a),
                                show: None,
                            },
                        );
                    }
                    if ui.button("+").clicked() {
                        push(pane, Action::AddLane);
                    }
                });
                let mut band = Band::begin(ui);
                let width = pattern_card::MEASURE.x + 2.0 * MARGIN;
                for measure in 1..=measures {
                    band.header(ui, measure, width);
                }
                if let Some(action) = band.finish(ui, pane.repeat) {
                    push(pane, action);
                }
                ui.end_row();
                for (index, lane) in pane.lanes.iter().enumerate() {
                    ui.label(&lane.name);
                    let mut block = None;
                    for measure in 1..=measures {
                        let covering = cursor::covering(pane, lane.id, measure);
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
                        let at = cursor::Cell {
                            lane: index,
                            measure,
                        };
                        let place = Place {
                            lane: lane.id,
                            at,
                            covering,
                            playing,
                            cursor: (cursor.focused && cursor.cell == at).then_some(cursor.moved),
                        };
                        if let Some(action) = cell(ui, pane, &place, &mut block) {
                            push(pane, action);
                        }
                    }
                    if let Some(block) = block {
                        block.finish(ui, pane.tracks);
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

/// Where one cell is and what is drawn on it.
struct Place<'a> {
    lane: u64,
    at: cursor::Cell,
    covering: Option<&'a PlacementEntry>,
    /// How far the playhead is through the measure.
    playing: Option<f32>,
    /// While the cursor is drawn here: whether a key moved it here this frame.
    cursor: Option<bool>,
}

/// One measure of a lane: a drop target, with its part of the covering placement's pattern,
/// from which the placement is dragged. `block` is the placement drawn on the cells left of
/// it, finished here once this cell is not part of it.
fn cell<'a>(
    ui: &mut egui::Ui,
    pane: &'a PatternSongPane,
    place: &Place,
    block: &mut Option<Block<'a>>,
) -> Option<Action> {
    let &Place {
        lane,
        at,
        covering,
        playing,
        cursor,
    } = place;
    let measure = at.measure;
    let size = pattern_card::MEASURE + egui::Vec2::splat(2.0 * MARGIN);
    let (outer, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let rect = outer.shrink(MARGIN);
    let placed = covering.and_then(|p| {
        let pattern = pane.patterns.iter().find(|e| e.id == p.pattern)?;
        Some((p, pattern))
    });
    if block.as_ref().map(|b| b.placement) != placed.map(|(p, _)| p.id) {
        if let Some(done) = block.take() {
            done.finish(ui, pane.tracks);
        }
    }
    if let Some((placement, pattern)) = placed {
        let opacity = if placement.disabled {
            COMMENTED_OUT
        } else {
            1.0
        };
        let open =
            block.get_or_insert_with(|| Block::begin(ui, placement.id, pattern, rect, opacity));
        open.extend(ui, pane.tracks, rect, measure - placement.measure);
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
    if let Some(moved) = cursor {
        (ui.painter()).rect_stroke(outer, 3.0, CURSOR, egui::StrokeKind::Inside);
        if moved {
            response.scroll_to_me(None);
        }
    }
    if response.clicked() || response.secondary_clicked() {
        cursor::click(ui, pane, at);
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
    if response.clicked() {
        return Some(Action::PlaySong {
            measure,
            show: Some(placement.pattern),
        });
    }
    response
        .secondary_clicked()
        .then_some(Action::ToggleComment(placement.id))
}
