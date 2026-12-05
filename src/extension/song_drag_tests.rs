//! `builtin/song` driven headless with the pointer: a placement dragged to another cell
//! moves, and the trash takes a placement out or deletes a pattern dragged from the Pattern
//! list.
use super::{context, frame};
use crate::extension::{Extensions, PATTERN_LIST, SONG};
use eframe::egui::{self, epaint::Shape, Event, Modifiers, PointerButton, Pos2, Rect};
use repl_extension_api::{
    clips::Track,
    pattern_song::{Action, LaneEntry, PatternEntry, PatternSongPane, PlacementEntry},
    Frame,
};
use std::cell::Cell;

/// Pattern 1 (two measures) placed at measure 1 of lane 3 ("Lane 1"); pattern 2 unplaced;
/// lane 5 ("Lane 2") empty. The Pattern list sits above the Song.
struct Song {
    ctx: egui::Context,
    extensions: Extensions,
    time: f64,
}

impl Song {
    fn new() -> Self {
        Self {
            ctx: context(),
            extensions: Extensions::default(),
            time: 0.0,
        }
    }

    /// One frame with `events`: its shapes and the actions the panes asked for.
    fn frame(&mut self, events: Vec<Event>) -> (Vec<Shape>, Vec<Action>) {
        let tracks = [Track {
            track_id: "t".into(),
            label: "Track 0".into(),
        }];
        let pattern = |id, measures| PatternEntry {
            id,
            track_id: "t".into(),
            name: format!("Pattern {id}"),
            measures,
            notes: vec![],
            playing: None,
        };
        let patterns = [pattern(1, 2), pattern(2, 1)];
        let lane = |id, name: &str| LaneEntry {
            id,
            name: name.into(),
        };
        let lanes = [lane(3, "Lane 1"), lane(5, "Lane 2")];
        let placements = [PlacementEntry {
            id: 4,
            lane: 3,
            pattern: 1,
            measure: 1,
            measures: 2,
        }];
        let actions = Cell::default();
        self.time += 0.05;
        let extensions = &mut self.extensions;
        let shapes = frame(&self.ctx, self.time, events, |ui| {
            let data = Frame {
                step_sequencer: None,
                pattern_song: Some(PatternSongPane {
                    tracks: &tracks,
                    patterns: &patterns,
                    auditioning: None,
                    lanes: &lanes,
                    placements: &placements,
                    playing_at: None,
                    actions: &actions,
                }),
                active_notes: &[],
                range: None,
                language: "en",
                audio: None,
                audio_comparison: None,
                clips: None,
                track_pitches: &[],
                signal_graph: None,
                voicevox: None,
            };
            ui.allocate_ui(egui::vec2(400.0, 60.0), |ui| {
                ui.push_id("list", |ui| extensions.show(PATTERN_LIST, ui, &data));
            });
            ui.push_id("song", |ui| extensions.show(SONG, ui, &data));
        });
        (shapes, actions.take())
    }

    /// Settles the layout, then drags from `from` to `to`; the actions of every frame.
    fn drag(
        &mut self,
        from: impl Fn(&[Shape]) -> Pos2,
        to: impl Fn(&[Shape]) -> Pos2,
    ) -> Vec<Action> {
        self.frame(vec![]);
        let (shapes, _) = self.frame(vec![]);
        let (from, to) = (from(&shapes), to(&shapes));
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut actions = vec![];
        let mut events = vec![vec![Event::PointerMoved(from)], vec![press(from, true)]];
        events.extend(
            (1..=6).map(|step| vec![Event::PointerMoved(from.lerp(to, step as f32 / 6.0))]),
        );
        events.push(vec![press(to, false)]);
        events.push(vec![]);
        for e in events {
            actions.extend(self.frame(e).1);
        }
        actions
    }
}

fn text_rect(shapes: &[Shape], needle: &str) -> Rect {
    let found = shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == needle => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{needle:?} is not drawn"))
}

/// The middle of the Song cell under the measure number `measure` on the lane `lane`.
fn cell(lane: &'static str, measure: u32) -> impl Fn(&[Shape]) -> Pos2 {
    move |shapes| {
        let header = text_rect(shapes, &measure.to_string());
        let lane = text_rect(shapes, lane);
        Pos2::new(header.left() + 20.0, lane.center().y)
    }
}

fn trash(shapes: &[Shape]) -> Pos2 {
    text_rect(shapes, "🗑").center()
}

#[test]
fn a_placement_dragged_from_its_second_measure_starts_where_it_is_dropped() {
    let actions = Song::new().drag(cell("Lane 1", 2), cell("Lane 2", 3));
    assert_eq!(
        actions,
        [Action::Move {
            placement: 4,
            lane: 5,
            measure: 3
        }]
    );
}

#[test]
fn the_trash_takes_a_dropped_placement_out() {
    let actions = Song::new().drag(cell("Lane 1", 1), trash);
    assert_eq!(actions, [Action::Remove(4)]);
}

#[test]
fn the_trash_deletes_a_pattern_dropped_from_the_pattern_list() {
    let from = |shapes: &[Shape]| {
        // The Pattern list's card is the topmost "Pattern 2".
        let found = shapes.iter().filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Pattern 2" => Some(text.pos),
            _ => None,
        });
        let top = found
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .expect("Pattern 2 is not drawn");
        top + egui::vec2(10.0, 5.0)
    };
    let actions = Song::new().drag(from, trash);
    assert_eq!(actions, [Action::DeletePattern(2)]);
}
