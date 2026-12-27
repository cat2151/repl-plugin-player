//! `builtin/song` driven headless with the pointer: a placement dragged to another cell
//! moves, a click on it plays from the clicked measure, a right click comments it out, and
//! the trash takes a placement out or deletes a pattern dragged from the Pattern list. The
//! keys move the cursor a click put on a cell, and act on the placement over it; the Pattern
//! list's keys audition its patterns in turn. How a placement is drawn is in [`block`].
use crate::extension::tests::{context, frame};
use crate::extension::{Extensions, PATTERN_LIST, SONG};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, epaint::Shape};
use repl_extension_api::{
    Frame,
    clips::Track,
    pattern_song::{Action, LaneEntry, PatternEntry, PatternNote, PatternSongPane, PlacementEntry},
};
use std::cell::Cell;

mod block;
mod repeat;

/// Pattern 1 (two measures, a note in each) placed at measure 1 of lane 3 ("Lane 1"); pattern
/// 2 unplaced; lane 5 ("Lane 2") empty. The Pattern list sits above the Song.
struct Song {
    ctx: egui::Context,
    extensions: Extensions,
    time: f64,
    /// Whether the placement is commented out.
    disabled: bool,
    /// The placement's lane and measure.
    placed: (u64, u32),
    auditioning: Option<u64>,
    /// The key actions the app sends the Song in the next frame.
    keys: Vec<&'static str>,
    /// The key actions the app sends the Pattern list in the next frame.
    list_keys: Vec<&'static str>,
    /// The measures repeated.
    repeat: Option<(u32, u32)>,
}

/// The ids the focus of the Song and the Pattern list is on.
fn song_focus() -> egui::Id {
    egui::Id::unique("song-focus")
}

fn list_focus() -> egui::Id {
    egui::Id::unique("list-focus")
}

impl Song {
    fn new() -> Self {
        Self {
            ctx: context(),
            extensions: Extensions::default(),
            time: 0.0,
            disabled: false,
            placed: (3, 1),
            auditioning: None,
            keys: vec![],
            list_keys: vec![],
            repeat: None,
        }
    }

    /// One frame with `events`: its shapes and the actions the panes asked for.
    fn frame(&mut self, events: Vec<Event>) -> (Vec<Shape>, Vec<Action>) {
        let tracks = [Track {
            track_id: "t".into(),
            label: "Track 0".into(),
        }];
        let pattern = |id, measures, notes| PatternEntry {
            id,
            track_id: "t".into(),
            name: format!("Pattern {id}"),
            measures,
            notes,
            playing: None,
        };
        let note = |pitch, start| PatternNote {
            pitch,
            start,
            end: start + 0.5,
        };
        let patterns = [
            pattern(1, 2, vec![note(60, 0.0), note(64, 1.0)]),
            pattern(2, 1, vec![]),
        ];
        let lane = |id, name: &str| LaneEntry {
            id,
            name: name.into(),
        };
        let lanes = [lane(3, "Lane 1"), lane(5, "Lane 2")];
        let placements = [PlacementEntry {
            id: 4,
            lane: self.placed.0,
            pattern: 1,
            measure: self.placed.1,
            measures: 2,
            disabled: self.disabled,
        }];
        let actions = Cell::default();
        let keys = std::mem::take(&mut self.keys);
        let list_keys = std::mem::take(&mut self.list_keys);
        self.time += 0.05;
        let extensions = &mut self.extensions;
        let shapes = frame(&self.ctx, self.time, events, |ui| {
            // The Pattern list's frame, or the Song's.
            let data = |list: bool| {
                let (focus, keys) = match list {
                    true => (list_focus(), &list_keys[..]),
                    false => (song_focus(), &keys[..]),
                };
                Frame {
                    step_sequencer: None,
                    pattern_song: Some(PatternSongPane {
                        tracks: &tracks,
                        removable: &[],
                        patterns: &patterns,
                        auditioning: self.auditioning,
                        scenes: &[],
                        auditioning_scene: None,
                        lanes: &lanes,
                        placements: &placements,
                        playing_at: None,
                        repeat: self.repeat,
                        actions: &actions,
                        focus,
                        keys,
                        error: None,
                    }),
                    active_notes: &[],
                    range: None,
                    language: "en",
                    audio: None,
                    audio_comparison: None,
                    clips: None,
                    tracks: None,
                    signal_graph: None,
                    pattern_sequencer: None,
                    voicevox: None,
                    buffers: None,
                }
            };
            ui.allocate_ui(egui::vec2(400.0, 60.0), |ui| {
                let data = data(true);
                ui.push_id("list", |ui| extensions.show(PATTERN_LIST, ui, &data));
            });
            let data = data(false);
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
        self.drag_with(PointerButton::Primary, from, to)
    }

    /// [`Song::drag`] with `button`.
    fn drag_with(
        &mut self,
        button: PointerButton,
        from: impl Fn(&[Shape]) -> Pos2,
        to: impl Fn(&[Shape]) -> Pos2,
    ) -> Vec<Action> {
        self.frame(vec![]);
        let (shapes, _) = self.frame(vec![]);
        let (from, to) = (from(&shapes), to(&shapes));
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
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

impl Song {
    /// One frame in which the app sends `keys`: its shapes and actions.
    fn press(&mut self, keys: &[&'static str]) -> (Vec<Shape>, Vec<Action>) {
        self.keys = keys.to_vec();
        self.frame(vec![])
    }

    /// The cell the cursor is drawn on, as its lane name and measure.
    fn cursor(&mut self) -> Option<(&'static str, u32)> {
        let (shapes, _) = self.frame(vec![]);
        let frame = shapes.iter().find_map(|shape| match shape {
            Shape::Rect(r) if r.stroke.color == egui::Color32::LIGHT_BLUE => Some(r.rect),
            _ => None,
        })?;
        let cells = ["Lane 1", "Lane 2"]
            .into_iter()
            .flat_map(|lane| (1..=4).map(move |measure| (lane, measure)));
        cells
            .into_iter()
            .find(|&(lane, measure)| frame.contains(cell(lane, measure)(&shapes)))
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

#[test]
fn a_left_click_on_a_placement_plays_from_the_clicked_measure_and_shows_its_pattern() {
    // A press and release at one place is a click.
    let actions = Song::new().drag(cell("Lane 1", 2), cell("Lane 1", 2));
    assert_eq!(
        actions,
        [Action::PlaySong {
            measure: 2,
            show: Some(1)
        }]
    );
}

#[test]
fn a_left_click_on_an_empty_cell_does_nothing() {
    let actions = Song::new().drag(cell("Lane 2", 2), cell("Lane 2", 2));
    assert_eq!(actions, []);
}

#[test]
fn a_right_click_on_a_placement_comments_it_out() {
    let actions = Song::new().drag_with(
        PointerButton::Secondary,
        cell("Lane 1", 2),
        cell("Lane 1", 2),
    );
    assert_eq!(actions, [Action::ToggleComment(4)]);
}

#[test]
fn a_right_click_on_an_empty_cell_does_nothing() {
    let actions = Song::new().drag_with(
        PointerButton::Secondary,
        cell("Lane 2", 2),
        cell("Lane 2", 2),
    );
    assert_eq!(actions, []);
}

#[test]
fn a_click_puts_the_cursor_on_its_cell_and_the_keys_move_it() {
    let mut song = Song::new();
    song.frame(vec![]);
    assert_eq!(song.cursor(), None, "a cursor before any click");
    song.drag(cell("Lane 2", 3), cell("Lane 2", 3));
    assert_eq!(song.cursor(), Some(("Lane 2", 3)));
    song.press(&["measure-prev", "lane-prev", "lane-prev"]);
    assert_eq!(song.cursor(), Some(("Lane 1", 2)));
    song.press(&["measure-prev", "measure-prev", "lane-next", "lane-next"]);
    assert_eq!(song.cursor(), Some(("Lane 2", 1)));
    song.press(&["measure-next"]);
    assert_eq!(song.cursor(), Some(("Lane 2", 2)));
}

#[test]
fn the_keys_act_on_the_placement_over_the_cursor() {
    let mut song = Song::new();
    // Measure 2 is the placement's second measure; a move goes from its start.
    song.drag(cell("Lane 1", 2), cell("Lane 1", 2));
    let pressed = |song: &mut Song, key| song.press(&[key]).1;
    let moved = |lane, measure| Action::Move {
        placement: 4,
        lane,
        measure,
    };
    assert_eq!(pressed(&mut song, "remove"), [Action::Remove(4)]);
    assert_eq!(pressed(&mut song, "comment"), [Action::ToggleComment(4)]);
    assert_eq!(pressed(&mut song, "move-right"), [moved(3, 2)]);
    assert_eq!(pressed(&mut song, "move-down"), [moved(5, 1)]);
    assert_eq!(pressed(&mut song, "move-up"), []);
    assert_eq!(pressed(&mut song, "move-left"), []);
    assert_eq!(pressed(&mut song, "place"), [], "nothing loops");
    song.press(&["lane-next"]);
    for key in ["remove", "comment", "move-right"] {
        assert_eq!(pressed(&mut song, key), [], "{key} on an empty cell");
    }
    song.auditioning = Some(2);
    assert_eq!(
        pressed(&mut song, "place"),
        [Action::Place {
            pattern: 2,
            lane: 5,
            measure: 2
        }]
    );
}

#[test]
fn the_cursor_follows_a_moved_placement_and_stays_when_the_move_is_refused() {
    let mut song = Song::new();
    song.drag(cell("Lane 1", 2), cell("Lane 1", 2));
    song.press(&["move-down"]);
    assert_eq!(song.cursor(), Some(("Lane 1", 2)), "the move was refused");
    song.press(&["move-down"]);
    song.placed = (5, 1);
    assert_eq!(song.cursor(), Some(("Lane 2", 1)));
}

#[test]
fn edit_auditions_the_placement_over_the_cursor_and_candidates_leave_for_the_pattern_list() {
    let mut song = Song::new();
    song.drag(cell("Lane 1", 2), cell("Lane 1", 2));
    assert_eq!(song.press(&["edit"]).1, [Action::Audition(1)]);
    song.press(&["lane-next"]);
    assert_eq!(song.press(&["edit"]).1, [], "edit on an empty cell");
    assert_eq!(song.press(&["candidates"]).1, [Action::FocusPatternList]);
}

#[test]
fn the_pattern_list_keys_audition_the_pattern_beside_the_looping_one() {
    let mut song = Song::new();
    // The first frame runs twice to lay the panes out; keys sent then would act twice.
    song.frame(vec![]);
    let mut pressed = |auditioning, keys: &[&'static str]| {
        song.auditioning = auditioning;
        song.list_keys = keys.to_vec();
        song.frame(vec![]).1
    };
    assert_eq!(pressed(None, &["next"]), [Action::Audition(1)]);
    assert_eq!(pressed(None, &["prev"]), [Action::Audition(1)]);
    assert_eq!(pressed(Some(1), &["next"]), [Action::Audition(2)]);
    assert_eq!(pressed(Some(1), &["prev"]), [], "at the first pattern");
    assert_eq!(pressed(Some(2), &["next"]), [], "at the last pattern");
    assert_eq!(
        pressed(None, &["next", "next", "prev"]),
        [
            Action::Audition(1),
            Action::Audition(2),
            Action::Audition(1)
        ]
    );
    assert_eq!(pressed(Some(2), &["song"]), [Action::FocusSong]);
}

#[test]
fn a_click_on_a_pattern_gives_the_pattern_list_focus() {
    let mut song = Song::new();
    let focused = |song: &Song| song.ctx.memory(|memory| memory.has_focus(list_focus()));
    song.frame(vec![]);
    assert!(!focused(&song));
    let card = |shapes: &[Shape]| {
        let found = shapes.iter().filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Pattern 2" => Some(text.pos),
            _ => None,
        });
        let top = found.min_by(|a, b| a.y.total_cmp(&b.y));
        top.expect("Pattern 2 is not drawn") + egui::vec2(10.0, 5.0)
    };
    let actions = song.drag(card, card);
    assert_eq!(actions, [Action::Audition(2)]);
    assert!(
        focused(&song),
        "the click left the Pattern list without focus"
    );
}
