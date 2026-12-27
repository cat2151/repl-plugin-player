//! What the app hands the Track Overview pane from a timeline snapshot.
use crate::gui::{
    clip_panes,
    tracks::{tracks, transport},
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Instant};
use timeline_view::projection::project_with_recording;

/// An audio track ahead of a MIDI track whose clip has one note, an evolve step sequence on
/// a third track, and a recording in progress.
fn snapshot() -> Value {
    json!({"sampleRate":48000, "state":{"tempo":120, "isPlaying":true, "playheadSamples":24000},
        "tracks":[
            {"trackIndex":0, "trackId":"vocals", "nodes":[], "clips":[
                {"clipId":"vocals::c1", "clipType":"audio", "filepath":"X:/takes/vox.wav",
                    "positionSamples":0, "durationSamples":96000}]},
            {"trackIndex":1, "trackId":"lead", "nodes":[], "clips":[
                {"clipId":"lead::c1", "clipType":"midi", "positionSamples":0,
                    "durationSamples":96000, "midi":{"tickResolution":480}}]},
            {"trackIndex":2, "trackId":"steps", "nodes":[], "clips":[]}],
        "sequence":{"track":2, "beats":0.5, "gate":0.5, "steps":[[60], [], [64, 67]]},
        "pendingRecording":{"startSeconds":1.0, "filepath":null},
        "view":{"tracks":[
            {"trackId":"vocals", "clips":[]},
            {"trackId":"lead", "clips":[{"clipId":"lead::c1", "events":[
                {"sample":0, "words":[0x2090_487f_u32]}, {"sample":100, "words":[0x2080_4800_u32]}]}]},
            {"trackId":"steps", "clips":[]}],
            "tempos":[], "signatures":[{"seconds":1, "numerator":3, "denominator":4}]}})
}

fn progress() -> Value {
    json!({"running":true, "filepath":"X:/takes/live.wav", "frames":24000, "sampleRate":48000})
}

#[test]
fn places_follow_the_tracks_the_song_colors() {
    let view = project_with_recording(&snapshot(), &progress());
    let names = HashMap::from([("lead::c1", "Intro")]);
    let tracks = tracks(&view, &names);
    let listed: Vec<String> = (clip_panes::tracks(Some(&view)).into_iter())
        .map(|track| track.track_id)
        .collect();
    for track in &tracks {
        let expected = listed.iter().position(|id| *id == track.id);
        assert_eq!(track.place, expected, "{}", track.id);
    }
    let places: Vec<_> = tracks.iter().map(|track| track.place).collect();
    // The recording is a track of its own, of audio only.
    assert_eq!(places, [None, Some(0), Some(1), None]);
    assert_eq!(tracks[1].clips[0].name, "Intro");
    assert_eq!(tracks[0].clips[0].name, "");
}

#[test]
fn steps_recordings_and_a_single_note_draw_a_row_each() {
    let view = project_with_recording(&snapshot(), &progress());
    let tracks = tracks(&view, &HashMap::new());
    let signatures = clip_panes::signatures(Some(&view));
    let clicks = std::cell::Cell::default();
    let read = transport(&view, Instant::now(), &tracks, &signatures, &clicks);
    let shapes = super::draw_tests::draw(read.tracks, read.signatures, read.end);
    let texts: Vec<String> = (shapes.iter())
        .filter_map(|shape| match shape {
            eframe::egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    for label in ["Track 0", "Track 1", "Track 2", "Track 3"] {
        assert!(texts.iter().any(|text| text == label), "{texts:?}");
    }
    assert!(texts.iter().any(|text| text == "live.wav"), "{texts:?}");
}
