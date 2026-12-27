use crate::projection::{project, View};
use crate::snapshot::{Projected, Snapshot};
use serde_json::{json, Value};

const RATE: f64 = 48000.0;

/// Eighths of 60, 62 and 64 on track 0, at `bpm` on the timeline and the arpeggio both; the
/// clock was at tick 1000 at 1 s.
fn snapshot(bpm: f64, playhead: f64) -> Value {
    let notes: Vec<Value> = [60, 62, 64]
        .iter()
        .enumerate()
        .map(|(i, pitch)| json!({"tick": i * 240, "length": 240, "pitch": pitch, "velocity": 100}))
        .collect();
    json!({"sampleRate": RATE, "state": {"tempo": bpm, "isPlaying": true, "playheadSamples": playhead},
        "tracks": [{"trackIndex": 0, "nodes": [], "clips": []}, {"trackIndex": 1, "nodes": [], "clips": []}],
        "view": {"tracks": [{"trackId": "a", "clips": []}, {"trackId": "b", "clips": []}],
            "tempos": [], "signatures": []},
        "arpeggio": {"track": 0.0, "notes": notes, "loopTicks": 720, "bpm": bpm,
            "place": {"sample": RATE, "tick": 1000.0}}})
}

/// (pitch, start, end) of the arpeggio's notes in order.
fn notes(view: &View) -> Vec<(u8, f64, f64)> {
    let index = view.arpeggio.expect("an arpeggio clip");
    let clip = view.tracks[index].clips.last().unwrap();
    let mut notes: Vec<_> = clip
        .notes
        .iter()
        .map(|n| (n.pitch, n.start, n.end))
        .collect();
    notes.sort_by(|a, b| a.1.total_cmp(&b.1));
    notes
}

/// The pitch at `beat`, and the notes joined end to start for 4 beats on each side of it,
/// from the timeline's start on.
fn sounding(view: &View, beat: f64) -> u8 {
    let notes = notes(view);
    assert!(
        notes.first().unwrap().1 <= (beat - 4.0).max(0.0) && notes.last().unwrap().2 >= beat + 4.0
    );
    assert!(notes
        .windows(2)
        .all(|pair| (pair[0].2 - pair[1].1).abs() < 1e-9));
    let found = notes.iter().find(|n| n.1 <= beat && beat < n.2).unwrap();
    found.0
}

#[test]
fn without_a_song_the_notes_are_where_the_clock_is() {
    // At 1 s the clock is at tick 1000: 40 ticks into the 62 that began at tick 960.
    let view = project(&snapshot(120.0, RATE));
    assert_eq!(view.playhead, 2.0);
    assert_eq!(sounding(&view, 2.0), 62);
    let start = notes(&view)
        .iter()
        .find(|n| n.1 <= 2.0 && 2.0 < n.2)
        .unwrap()
        .1;
    assert!((start - (2.0 - 40.0 / 480.0)).abs() < 1e-9);
    // At another tempo, the same tick is at another beat.
    let view = project(&snapshot(60.0, RATE));
    assert_eq!(view.playhead, 1.0);
    assert_eq!(sounding(&view, 1.0), 62);
    assert_eq!(sounding(&view, 1.0 + 0.5 - 40.0 / 480.0 + 0.01), 64);
    assert!(view.tracks[1].clips.is_empty());
}

#[test]
fn nothing_shows_before_the_clock_has_a_place_or_on_other_tracks() {
    let mut data = snapshot(120.0, RATE);
    data["arpeggio"]["place"] = Value::Null;
    assert_eq!(project(&data).arpeggio, None);
    data["arpeggio"]["track"] = json!(5.0);
    data["arpeggio"]["place"] = json!({"sample": RATE, "tick": 1000.0});
    assert_eq!(project(&data).arpeggio, None);
}

#[test]
fn the_notes_follow_the_playhead_without_building_the_view_again() {
    let mut projected = Projected::default();
    let take = |projected: &mut Projected, data: Value| {
        let view = projected.take(&Snapshot::from(data), None);
        let beat = view.playhead;
        let pitch = sounding(&view, beat);
        projected.put(view);
        (beat, pitch)
    };
    let mut data = snapshot(120.0, RATE);
    data["arpeggio"]["place"] = Value::Null;
    let view = projected.take(&Snapshot::from(data.clone()), None);
    assert_eq!(view.arpeggio, None);
    projected.put(view);
    // Once the clock has a place, then 60 s later, the playhead's note is the clock's.
    data["arpeggio"]["place"] = json!({"sample": RATE, "tick": 1000.0});
    assert_eq!(take(&mut projected, data.clone()), (2.0, 62));
    data["state"]["playheadSamples"] = json!(RATE * 61.0);
    data["arpeggio"]["place"] = json!({"sample": RATE * 61.0, "tick": 1000.0 + 60.0 * 960.0});
    assert_eq!(take(&mut projected, data), (122.0, 62));
}

#[test]
fn with_a_song_the_notes_come_round_with_its_loop() {
    let mut data = snapshot(120.0, RATE * 1.9);
    data["arpeggio"]["songEnd"] = json!(RATE * 2.0);
    data["arpeggio"]["place"] = Value::Null;
    let state = &mut data["state"];
    state["loopEnabled"] = json!(true);
    state["loopStartSamples"] = json!(0);
    state["loopEndSamples"] = json!(RATE * 2.0);
    let view = project(&data);
    // The loop of 4 beats is shorter than what is placed, so all of it is.
    let all = notes(&view);
    assert_eq!(all.first().unwrap().1, 0.0);
    assert_eq!(all.last().unwrap().2, 4.0);
    assert_eq!(all.len(), 8);
    assert!(all
        .iter()
        .all(|n| n.0 == [60, 62, 64][(n.1 * 2.0).round() as usize % 3]));
    // In a longer loop, the part at its start is placed when the playhead nears its end.
    data["arpeggio"]["songEnd"] = json!(RATE * 60.0);
    data["state"]["loopEndSamples"] = json!(RATE * 60.0);
    data["state"]["playheadSamples"] = json!(RATE * 59.5);
    let view = project(&data);
    let all = notes(&view);
    assert_eq!(all.first().unwrap().1, 0.0);
    assert!(all.iter().all(|n| n.2 <= 120.0));
    assert!(all.iter().any(|n| n.1 <= 119.0 && n.2 > 119.0));
    assert!(!all.iter().any(|n| n.1 > 20.0 && n.2 < 100.0));
}
