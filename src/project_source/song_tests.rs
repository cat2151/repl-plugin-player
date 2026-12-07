use super::*;
use std::io::Read;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/cat-smf-editor-source.uapmdz"
);
const TRACK: &str = "cat-smf-editor:track:1";

fn entry(name: &str) -> Vec<u8> {
    let file = std::fs::File::open(FIXTURE).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn fixture_request() -> Value {
    let meta: Value = serde_json::from_slice(&entry(super::super::META)).unwrap();
    let tracks: Vec<usize> = serde_json::from_value(meta["tracks"].clone()).unwrap();
    let smf = entry(super::super::SMF);
    request(&smf, &tracks, &[TRACK.to_owned()]).unwrap()
}

/// The Note On pitches and ticks of `clips/0.mid`, the Song as cat-smf-editor exported it.
fn exported_note_ons() -> Vec<(u8, u64)> {
    let bytes = entry("clips/0.mid");
    let smf = Smf::parse(&bytes).unwrap();
    assert_eq!(smf.header.timing, Timing::Metrical(480.into()));
    let mut out = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0;
        for event in track {
            tick += u64::from(event.delta.as_int());
            if let TrackEventKind::Midi {
                message: MidiMessage::NoteOn { key, vel },
                ..
            } = event.kind
            {
                if vel > 0 {
                    out.push((key.as_int(), tick));
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_fixture_gives_its_patterns_and_the_song_with_its_scene_expanded() {
    let request = fixture_request();
    let patterns = request["patterns"].as_array().unwrap();
    let shape: Vec<_> = (patterns.iter())
        .map(|p| {
            (
                p["trackId"].clone(),
                p["name"].clone(),
                p["measures"].clone(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (json!(TRACK), json!("Pattern 1"), json!(1)),
            (json!(TRACK), json!("Pattern 2"), json!(1))
        ]
    );
    let pitch = |p: &Value| -> Vec<u32> {
        (p["events"].as_array().unwrap().iter())
            .map(|e| e["words"][0].as_u64().unwrap() as u32)
            .filter(|w| (w >> 20) & 15 == 9)
            .map(|w| (w >> 8) & 127)
            .collect()
    };
    assert_eq!([pitch(&patterns[0]), pitch(&patterns[1])], [[48], [55]]);
    let placements: Vec<_> = (request["placements"].as_array().unwrap().iter())
        .map(|p| {
            (
                p["pattern"].as_u64().unwrap(),
                p["lane"].as_u64().unwrap(),
                p["measure"].as_u64().unwrap(),
                p["disabled"].as_bool().unwrap(),
            )
        })
        .collect();
    // Scene A at measure 1 (Pattern 1 on its lane 1, Pattern 2 a measure later on its lane 2),
    // then Pattern 2 alone at measure 3: three lanes.
    assert_eq!(
        placements,
        [(0, 0, 1, false), (1, 1, 2, false), (1, 2, 3, false)]
    );

    // The same notes where the export sounds them.
    let collection = pattern_song::request::collection(&request).unwrap();
    let mut sounded: Vec<(u8, u64)> = (collection.render().iter())
        .flat_map(|r| {
            (r.events.iter())
                .filter(|e| (e.words[0] >> 20) & 15 == 9 && e.words[0] & 127 > 0)
                .map(|e| (((e.words[0] >> 8) & 127) as u8, r.start_tick + e.tick))
                .collect::<Vec<_>>()
        })
        .collect();
    sounded.sort();
    assert_eq!(sounded, exported_note_ons());
    assert_eq!(sounded, [(48, 0), (55, 1920), (55, 3840)]);
}

#[test]
fn a_container_no_project_track_plays_alone_gives_no_pattern() {
    let smf = entry(super::super::SMF);
    for tracks in [vec![], vec![1, 1]] {
        let ids = vec![TRACK.to_owned(); tracks.len()];
        let request = request(&smf, &tracks, &ids).unwrap();
        // The Scene stays, without the cells of the patterns left out.
        let scene = json!({"name": "A", "measures": 2, "cells": []});
        assert_eq!(
            request,
            json!({"patterns": [], "placements": [], "scenes": [scene]})
        );
    }
}

#[test]
fn the_fixture_gives_its_scene_with_a_cell_per_pattern() {
    let request = fixture_request();
    let scenes = request["scenes"].as_array().unwrap();
    let shape: Vec<_> = (scenes.iter())
        .map(|s| (s["name"].clone(), s["measures"].clone()))
        .collect();
    assert_eq!(shape, [(json!("A"), json!(2))]);
    let cells: Vec<_> = (scenes[0]["cells"].as_array().unwrap().iter())
        .map(|c| {
            (
                c["pattern"].as_u64().unwrap(),
                c["lane"].as_u64().unwrap(),
                c["measure"].as_u64().unwrap(),
                c["disabled"].as_bool().unwrap(),
            )
        })
        .collect();
    // Pattern 1 on lane 1 at measure 0, Pattern 2 on lane 2 at measure 1.
    assert_eq!(cells, [(0, 0, 0, false), (1, 1, 1, false)]);
    let collection = pattern_song::request::collection(&request).unwrap();
    assert_eq!(collection.scenes.len(), 1);
}

/// One track: a 3/4 time signature at tick 0.
fn three_four() -> Vec<u8> {
    let mut smf = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk\0\0\0\x0c".to_vec();
    smf.extend_from_slice(&[0, 0xff, 0x58, 4, 3, 2, 24, 8, 0, 0xff, 0x2f, 0]);
    smf
}

#[test]
fn a_meter_but_four_four_is_not_restored() {
    let error = request(&three_four(), &[], &[]).unwrap_err();
    assert!(error.contains("3/4"), "{error}");
}
