//! cat-smf-editor's patterns, Song and Scenes, read from its bundled editing SMF into the shape
//! `repl.patternSong.replace` takes. The Song's Scene placements are expanded into pattern
//! placements, one lane per Song lane and Scene lane.
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use pattern_song::{MEASURE_TICKS, TICKS_PER_BEAT};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, VecDeque};

const SCENES: &[u8] = b"\x7dcat-smf-editor\0scenes\0";
const PATTERN: &[u8] = b"\x7dcat-smf-editor\0pattern\0";
const CONTAINER: &[u8] = b"\x7dcat-smf-editor\0pattern-container\0";

#[derive(Deserialize)]
struct Meter {
    numerator: u8,
    exponent: u8,
    ticks: u64,
}

#[derive(Deserialize)]
struct PatternRecord {
    id: u64,
    kind: String,
    name: String,
    meters: Vec<Meter>,
}

#[derive(Deserialize)]
struct Scenes {
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    song_lanes: Vec<u64>,
    #[serde(default)]
    song: Vec<Placement>,
}

#[derive(Deserialize)]
struct Scene {
    id: u64,
    name: String,
    meters: Vec<Meter>,
    lanes: Vec<u64>,
    cells: Vec<Cell>,
}

/// `measure` starts at 0 inside the Scene.
#[derive(Deserialize)]
struct Cell {
    lane: u64,
    measure: u64,
    pattern: u64,
    #[serde(default)]
    disabled: bool,
}

#[derive(Deserialize)]
enum Part {
    Pattern(u64),
    Scene(u64),
}

/// `measure` starts at 1.
#[derive(Deserialize)]
struct Placement {
    lane: u64,
    measure: u64,
    part: Part,
    #[serde(default)]
    disabled: bool,
}

/// One channel voice message at a tick of the SMF track.
struct Message {
    tick: u64,
    status: u8,
    data: [u8; 2],
}

struct Found {
    track: usize,
    tick: u64,
    record: PatternRecord,
}

/// The request for `smf`, whose track `tracks[i]` the project's track `track_ids[i]` plays.
/// A pattern whose container is played by no project track, or by more than one (its layers
/// split), is left out with its placements.
pub(crate) fn request(smf: &[u8], tracks: &[usize], track_ids: &[String]) -> Result<Value, String> {
    let smf = Smf::parse(smf).map_err(|e| format!("source.mid: {e}"))?;
    let Timing::Metrical(division) = smf.header.timing else {
        return Err("source.mid: SMPTE timing is not restored".into());
    };
    let division = u64::from(division.as_int());
    if division == 0 {
        return Err("source.mid: division 0".into());
    }
    let scale = |tick: u64| -> Result<u64, String> {
        let scaled = u128::from(tick) * u128::from(TICKS_PER_BEAT);
        if scaled % u128::from(division) != 0 {
            return Err(format!(
                "source.mid: tick {tick} at division {division} is not a tick at {TICKS_PER_BEAT}"
            ));
        }
        u64::try_from(scaled / u128::from(division)).map_err(|e| e.to_string())
    };
    let mut scenes = None;
    let mut found = Vec::new();
    let mut messages: Vec<Vec<Message>> = Vec::new();
    let mut containers = Vec::new();
    for (track, events) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut own = Vec::new();
        for event in events {
            tick += u64::from(event.delta.as_int());
            match event.kind {
                TrackEventKind::Midi { channel, message } => {
                    let (status, data) = bytes(message);
                    own.push(Message {
                        tick,
                        status: status | channel.as_int(),
                        data,
                    });
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(numerator, exponent, ..)) => {
                    if (numerator, exponent) != (4, 2) {
                        return Err(not_four_four(numerator, exponent));
                    }
                }
                TrackEventKind::Meta(MetaMessage::SequencerSpecific(data)) => {
                    if let Some(json) = data.strip_prefix(SCENES) {
                        let parsed: Scenes =
                            serde_json::from_slice(json).map_err(|e| format!("scenes: {e}"))?;
                        scenes = Some(parsed);
                    } else if let Some(json) = data.strip_prefix(PATTERN) {
                        let record: PatternRecord =
                            serde_json::from_slice(json).map_err(|e| format!("pattern: {e}"))?;
                        found.push(Found {
                            track,
                            tick,
                            record,
                        });
                    } else if data.starts_with(CONTAINER) {
                        containers.push(track);
                    }
                }
                _ => {}
            }
        }
        messages.push(own);
    }
    let mut patterns = Vec::new();
    let mut index = HashMap::new();
    // The virtual keyboard's phrase is never placed.
    for f in found.iter().filter(|f| f.record.kind != "loop") {
        let players: Vec<usize> = (tracks.iter().enumerate())
            .filter(|(_, smf_track)| **smf_track == f.track)
            .map(|(i, _)| i)
            .collect();
        let player = match (players.as_slice(), containers.contains(&f.track)) {
            ([player], true) => *player,
            _ => continue,
        };
        let track_id = track_ids
            .get(player)
            .ok_or(format!("No project track {player}"))?;
        let mut length = 0;
        for meter in &f.record.meters {
            four_four(meter, division)?;
            length += meter.ticks;
        }
        let events = body(&messages[f.track], f.tick, f.tick + length)?;
        let events = (events.iter())
            .map(|m| -> Result<Value, String> {
                let word = 0x2000_0000
                    | u32::from(m.status) << 16
                    | u32::from(m.data[0]) << 8
                    | u32::from(m.data[1]);
                Ok(json!({"tick": scale(m.tick - f.tick)?, "words": [word]}))
            })
            .collect::<Result<Vec<_>, _>>()?;
        index.insert(f.record.id, patterns.len());
        patterns.push(json!({"trackId": track_id, "name": f.record.name,
            "measures": f.record.meters.len(), "events": events}));
    }
    let placements = placements(scenes.as_ref(), &index, division)?;
    let scenes = scene_requests(scenes.as_ref(), &index, division)?;
    Ok(json!({"patterns": patterns, "placements": placements, "scenes": scenes}))
}

/// Every Scene, placed in the Song or not, with the cells of the patterns in `index`.
fn scene_requests(
    scenes: Option<&Scenes>,
    index: &HashMap<u64, usize>,
    division: u64,
) -> Result<Vec<Value>, String> {
    let Some(scenes) = scenes else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for scene in &scenes.scenes {
        for meter in &scene.meters {
            four_four(meter, division)?;
        }
        let mut cells = Vec::new();
        for c in &scene.cells {
            let lane = (scene.lanes.iter().position(|l| *l == c.lane))
                .ok_or(format!("scenes: Scene {} has no lane {}", scene.id, c.lane))?;
            if let Some(pattern) = index.get(&c.pattern) {
                cells.push(
                    json!({"pattern": pattern, "lane": lane, "measure": c.measure,
                    "disabled": c.disabled}),
                );
            }
        }
        out.push(json!({"name": scene.name, "measures": scene.meters.len(), "cells": cells}));
    }
    Ok(out)
}

fn not_four_four(numerator: u8, exponent: u8) -> String {
    format!(
        "source.mid: {numerator}/{} is not restored; patterns and the Song are 4/4",
        1u64 << exponent.min(63)
    )
}

fn four_four(meter: &Meter, division: u64) -> Result<(), String> {
    if (meter.numerator, meter.exponent) != (4, 2) {
        return Err(not_four_four(meter.numerator, meter.exponent));
    }
    if meter.ticks * TICKS_PER_BEAT != MEASURE_TICKS * division {
        return Err(format!(
            "source.mid: a 4/4 measure of {} ticks",
            meter.ticks
        ));
    }
    Ok(())
}

/// The status' high nibble and the data bytes; a one-byte message has 0 second.
fn bytes(message: MidiMessage) -> (u8, [u8; 2]) {
    match message {
        MidiMessage::NoteOff { key, vel } => (0x80, [key.as_int(), vel.as_int()]),
        MidiMessage::NoteOn { key, vel } => (0x90, [key.as_int(), vel.as_int()]),
        MidiMessage::Aftertouch { key, vel } => (0xa0, [key.as_int(), vel.as_int()]),
        MidiMessage::Controller { controller, value } => {
            (0xb0, [controller.as_int(), value.as_int()])
        }
        MidiMessage::ProgramChange { program } => (0xc0, [program.as_int(), 0]),
        MidiMessage::ChannelAftertouch { vel } => (0xd0, [vel.as_int(), 0]),
        MidiMessage::PitchBend { bend } => {
            let value = bend.0.as_int();
            (0xe0, [(value & 127) as u8, (value >> 7) as u8])
        }
    }
}

/// The messages of a pattern stored at `[start, end)`, as cat-smf-editor cuts its body: a
/// Note Off pairs with the earliest held Note On of its key, and one at `end` belongs to
/// a note started inside.
fn body(messages: &[Message], start: u64, end: u64) -> Result<Vec<&Message>, String> {
    let inside = |tick: u64| (start..end).contains(&tick);
    let mut held: BTreeMap<(u8, u8), VecDeque<u64>> = BTreeMap::new();
    let mut out = Vec::new();
    for m in messages {
        let kind = m.status & 0xf0;
        let on = kind == 0x90 && m.data[1] > 0;
        let off = kind == 0x80 || (kind == 0x90 && m.data[1] == 0);
        let key = (m.status & 15, m.data[0]);
        if on {
            held.entry(key).or_default().push_back(m.tick);
            if inside(m.tick) {
                out.push(m);
            }
        } else if off {
            let onset = held.get_mut(&key).and_then(VecDeque::pop_front);
            if onset.is_some_and(inside) {
                if m.tick > end {
                    return Err("source.mid: a note crosses its pattern's end".into());
                }
                out.push(m);
            }
        } else if inside(m.tick) {
            out.push(m);
        }
    }
    Ok(out)
}

/// The Song's placements of the patterns in `index`, a Scene's cells each placed where the
/// Scene puts them, on a lane per Song lane and Scene lane (none for a pattern placed alone).
fn placements(
    scenes: Option<&Scenes>,
    index: &HashMap<u64, usize>,
    division: u64,
) -> Result<Vec<Value>, String> {
    let Some(scenes) = scenes else {
        return Ok(Vec::new());
    };
    let mut song: Vec<&Placement> = scenes.song.iter().collect();
    let order = |lane: u64, lanes: &[u64]| lanes.iter().position(|l| *l == lane);
    song.sort_by_key(|p| (order(p.lane, &scenes.song_lanes), p.measure));
    let mut lanes: Vec<(u64, Option<u64>)> = Vec::new();
    let mut lane = |key| match lanes.iter().position(|k| *k == key) {
        Some(i) => i,
        None => {
            lanes.push(key);
            lanes.len() - 1
        }
    };
    let mut out = Vec::new();
    let mut place = |pattern: u64, lane: usize, measure: u64, disabled: bool| {
        if let Some(pattern) = index.get(&pattern) {
            out.push(json!({"pattern": pattern, "lane": lane, "measure": measure,
                "disabled": disabled}));
        }
    };
    for p in song {
        match p.part {
            Part::Pattern(pattern) => place(pattern, lane((p.lane, None)), p.measure, p.disabled),
            Part::Scene(id) => {
                let scene = (scenes.scenes.iter())
                    .find(|s| s.id == id)
                    .ok_or(format!("scenes: no Scene {id}"))?;
                for meter in &scene.meters {
                    four_four(meter, division)?;
                }
                let mut cells: Vec<&Cell> = scene.cells.iter().collect();
                cells.sort_by_key(|c| (order(c.lane, &scene.lanes), c.measure));
                for c in cells {
                    let at = lane((p.lane, Some(c.lane)));
                    place(
                        c.pattern,
                        at,
                        p.measure + c.measure,
                        p.disabled || c.disabled,
                    );
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "song_tests.rs"]
mod tests;
