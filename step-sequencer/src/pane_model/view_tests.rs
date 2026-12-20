//! The grid the GUI draws, read from a timeline snapshot as `src/timeline-read.js` and
//! `src/timeline-midi.js` give it. The S numbers are the rows of the step sequencer spec.
use super::{set_zoom, shown, track_id};
use repl_extension_api::step_sequencer::{Cell, Gesture, RowSet};
use serde_json::{json, Value};
use timeline_view::Snapshot;

fn on(tick: u64, pitch: u32) -> Value {
    json!({"tick":tick, "words":[0x4090_0000u32 | pitch << 8, 100u32 << 25]})
}

fn off(tick: u64, pitch: u32) -> Value {
    json!({"tick":tick, "words":[0x4080_0000u32 | pitch << 8, 0]})
}

/// Track `t1` holding one four-measure 4/4 clip at 120 BPM and 48 kHz with `events`.
fn snapshot(events: Value) -> Snapshot {
    json!({"state":{"tempo":120.0, "isPlaying":false, "playheadSamples":0, "loopEnabled":false},
        "sampleRate":48000.0, "view":{"tempos":[], "signatures":[], "tracks":[]},
        "tracks":[{"trackIndex":0, "trackId":"t1", "clips":[{"clipId":"c1", "clipType":"midi",
            "positionSamples":0, "durationSamples":384001, "sourceOffsetSamples":0,
            "tempo":120.0, "tickResolution":480, "midi":{"tickResolution":480, "events":events}}]}]})
    .into()
}

fn row(grid: &repl_extension_api::step_sequencer::Grid, pitch: u8) -> usize {
    grid.rows.iter().position(|row| row.pitch == pitch).unwrap()
}

#[test]
fn s45_s47_cells_ends_labels_and_the_spread_of_the_notes() {
    // C4 over steps 1..3 and G4 over step 5.
    let events = json!([on(0, 60), off(360, 60), on(480, 67), off(600, 67), [0]]);
    let shown = shown("view-cells", &snapshot(events), "t1", None, None);
    assert_eq!(shown.error, None);
    assert_eq!(shown.rows, Some(RowSet::Chord));
    let grid = shown.grid.unwrap();
    assert_eq!(grid.steps, 16);
    let c4 = &grid.rows[row(&grid, 60)];
    assert_eq!(c4.label, "C4");
    assert!(!c4.black);
    assert_eq!(
        c4.cells[..4],
        [
            Cell::Head { aligned: true },
            Cell::Continuation { aligned: true },
            Cell::Continuation { aligned: true },
            Cell::Empty
        ]
    );
    // C4 ends inside its third step.
    assert_eq!(c4.ends[..4], [false, false, true, false]);
    assert_eq!(grid.spread, Some((row(&grid, 67), row(&grid, 60))));
    assert_eq!(grid.tonic, Some(0));
    assert_eq!(grid.playing, None);
    // S42: the cursor starts on the row nearest D#4, between C4 and G4 (the lower on a tie),
    // on step 1.
    assert_eq!(grid.cursor, (62, 0));
    assert_eq!(track_id("view-cells"), None);
}

#[test]
fn s62_s67_a_drag_shows_its_notes_and_takes_the_cursor_before_it_is_made() {
    let snapshot = snapshot(json!([[0]]));
    let draw = Gesture::Draw(vec![(60, 2), (62, 4)]);
    let shown = shown("view-drag", &snapshot, "t1", Some(&draw), None);
    let grid = shown.grid.unwrap();
    // Step 4 takes the row between C4 and D4: C4, which joins the note at step 3.
    let c4 = &grid.rows[row(&grid, 60)].cells;
    assert_eq!(c4[2], Cell::Head { aligned: true });
    assert_eq!(c4[3], Cell::Continuation { aligned: true });
    assert_eq!(
        grid.rows[row(&grid, 62)].cells[4],
        Cell::Head { aligned: true }
    );
    assert_eq!(grid.cursor, (62, 4));
    // The clip itself is unchanged: without the drag there is no note.
    let plain = super::shown("view-drag", &snapshot, "t1", None, None);
    let grid = plain.grid.unwrap();
    assert!(grid
        .rows
        .iter()
        .all(|row| row.cells.iter().all(|&c| c == Cell::Empty)));
    assert_eq!(plain.content, shown.content);

    let resize = Gesture::Resize {
        pitch: 60,
        step: 0,
        to: 3,
    };
    let events = json!([on(0, 60), off(120, 60), [0]]);
    let snapshot = self::snapshot(events);
    let shown = super::shown("view-drag", &snapshot, "t1", Some(&resize), None);
    let grid = shown.grid.unwrap();
    assert_eq!(
        grid.rows[row(&grid, 60)].ends[..4],
        [false, false, false, true]
    );
    assert_eq!(grid.cursor, (60, 3));
    // S66: the content a drag started on changes with the clip's events.
    assert_ne!(shown.content, plain.content);
}

#[test]
fn s04_the_playing_step_follows_the_playhead_in_the_shown_measure() {
    let snapshot = snapshot(json!([[0]]));
    let at = |beat| shown("view-playing", &snapshot, "t1", None, Some(beat));
    assert_eq!(at(1.3).grid.unwrap().playing, Some(5));
    // Measure 2 is not shown.
    assert_eq!(at(4.0).grid.unwrap().playing, None);
}

#[test]
fn s4a_s81_a_track_without_a_clip_at_the_measure_has_no_grid_and_says_why() {
    let mut snapshot = snapshot(json!([[0]]));
    snapshot.light["tracks"][0]["clips"] = json!([]);
    let shown = shown("view-empty", &snapshot, "t1", None, None);
    assert!(shown.grid.is_none());
    assert_eq!(
        shown.error.as_deref(),
        Some("Measure 1 is outside the clip")
    );
    let missing = super::shown("view-empty", &snapshot, "t9", None, None);
    assert_eq!(missing.error.as_deref(), Some("stepSequencer: no track t9"));
}

#[test]
fn the_pages_are_offered_only_where_a_clip_holds_the_measure() {
    let mut snapshot = snapshot(json!([[0]]));
    let pages = |snapshot: &Snapshot| {
        let shown = shown("view-pages", snapshot, "t1", None, None);
        (shown.previous_page, shown.next_page)
    };
    assert_eq!(pages(&snapshot), (false, true));
    // A one-measure clip, as a pattern's audition is.
    snapshot.light["tracks"][0]["clips"][0]["durationSamples"] = json!(96000);
    assert_eq!(pages(&snapshot), (false, false));
}

#[test]
fn listed_rows_take_their_names_and_no_scale_is_drawn() {
    let names = super::pane::names(&json!([[60, "kick"], [61, "a rim"], [62, null]])).unwrap();
    super::PANES.with_borrow_mut(|panes| {
        let pane = panes.entry("view-listed".to_owned()).or_default();
        pane.names = names;
    });
    // E4 is not listed.
    let snapshot = snapshot(json!([on(0, 64), off(120, 64)]));
    let shown = shown("view-listed", &snapshot, "t1", None, None);
    assert_eq!(shown.rows, None);
    let grid = shown.grid.unwrap();
    let labels: Vec<_> = grid.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["E4", "D4", "61 a rim", "60 kick"]);
    assert_eq!(grid.tonic, None);
    for row in &grid.rows {
        assert!(!row.black && row.outside.iter().all(|outside| !outside));
    }
}

#[test]
fn s71_the_zoom_is_kept_with_its_lower_limit() {
    let snapshot = snapshot(json!([[0]]));
    set_zoom("view-zoom", 2.5);
    assert_eq!(shown("view-zoom", &snapshot, "t1", None, None).zoom, 2.5);
    set_zoom("view-zoom", 0.1);
    assert_eq!(shown("view-zoom", &snapshot, "t1", None, None).zoom, 0.5);
}

#[test]
fn an_edit_read_with_the_same_light_part_is_drawn() {
    let placed = snapshot(json!([on(0, 60), off(120, 60)]));
    let content = |snapshot: &Snapshot| shown("view-edit", snapshot, "t1", None, None).content;
    let before = content(&placed);
    let mut removed = snapshot(json!([]));
    removed.light = placed.light.clone();
    assert_ne!(content(&removed), before);
    assert_eq!(content(&placed), before);
}
