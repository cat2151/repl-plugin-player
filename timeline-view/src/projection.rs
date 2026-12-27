use crate::clock::Clock;
use crate::events::project_events;
pub use crate::events::Event;
use crate::notes::{integer, notes_at};
use serde_json::Value;
use std::path::PathBuf;

pub struct Note {
    pub pitch: u8,
    pub group: u8,
    pub channel: u8,
    pub start: f64,
    pub end: f64,
    pub open: bool,
}

pub struct Clip {
    pub label: String,
    pub start: f64,
    pub end: f64,
    pub muted: bool,
    pub audio: Option<Audio>,
    pub notes: Vec<Note>,
    pub events: Vec<Event>,
    /// Where the events are stored, for a MIDI clip whose stored events were read.
    pub stored: Option<Stored>,
}

pub struct Stored {
    pub clip_id: String,
    pub tick_resolution: u64,
}

pub struct Audio {
    pub path: PathBuf,
    pub live_frames: Option<u32>,
    pub(crate) points: Vec<(f64, f64)>, // timeline beat, source seconds
}

impl Audio {
    pub fn source_seconds(&self, beat: f64) -> f64 {
        let index = self
            .points
            .partition_point(|(position, _)| *position <= beat)
            .clamp(1, self.points.len() - 1);
        let (left, from) = self.points[index - 1];
        let (right, to) = self.points[index];
        if right <= left {
            return from;
        }
        from + (to - from) * ((beat - left) / (right - left)).clamp(0.0, 1.0)
    }
}

impl Track {
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty() && !self.has_processing && self.sounding.is_none()
    }

    pub fn audio_only(&self) -> bool {
        !self.clips.is_empty() && self.clips.iter().all(|clip| clip.audio.is_some())
    }

    /// The plugins' names on one line, joined as they are wired.
    pub fn plugin_names(&self) -> String {
        let separator = if self.plugins_serial { " → " } else { ", " };
        self.plugins.join(separator)
    }
}

/// The sound an evolve slot holds on this track; `gain` is linear, 0 when silent.
pub struct Sounding {
    pub label: String,
    pub gain: f32,
    /// evolve's RETIRING slot state: the gain only falls.
    pub fading_out: bool,
}

pub struct Track {
    pub id: String,
    pub index: usize,
    pub admitted_to_mix: bool,
    pub plugins: Vec<String>,
    pub plugins_serial: bool,
    pub has_processing: bool,
    pub sounding: Option<Sounding>,
    pub clips: Vec<Clip>,
    pub low: u8,
    pub high: u8,
}

pub struct Signature {
    pub start: f64,
    pub numerator: u32,
    pub denominator: u32,
}

pub struct View {
    pub tracks: Vec<Track>,
    pub end: f64,
    pub playhead: f64,
    /// BPM at the playhead.
    pub tempo: f64,
    pub playing: bool,
    pub recording: bool,
    pub latest_recording: Option<(String, String)>,
    pub loop_start: Option<f64>,
    pub loop_end: Option<f64>,
    pub signatures: Vec<Signature>,
    pub clock: Clock,
    /// The track whose last clip is the realtime arpeggio's, placed again at every refresh.
    pub arpeggio: Option<usize>,
}

impl View {
    /// The timeline seconds at `beat`.
    pub fn seconds(&self, beat: f64) -> f64 {
        self.clock.seconds(beat)
    }

    /// The timeline beat at `seconds`, the inverse of [`Self::seconds`].
    pub fn beat(&self, seconds: f64) -> f64 {
        self.clock.beat(seconds)
    }

    /// Lowest and highest pitch over every note in every clip.
    pub fn pitch_range(&self) -> Option<(u8, u8)> {
        let mut pitches = self
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .flat_map(|c| &c.notes)
            .map(|n| n.pitch);
        let first = pitches.next()?;
        Some(pitches.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// The playhead `seconds` after the snapshot, at the snapshot's tempo and wrapped into
    /// the loop.
    pub fn playhead_after(&self, seconds: f64) -> f64 {
        if !self.playing {
            return self.playhead;
        }
        let beat = self.playhead + seconds * self.tempo / 60.0;
        match (self.loop_start, self.loop_end) {
            (Some(start), Some(end)) if beat >= end && self.playhead < end => {
                start + (beat - start) % (end - start)
            }
            _ => beat,
        }
    }
}

pub fn number(value: &Value, default: f64) -> f64 {
    value.as_f64().filter(|n| n.is_finite()).unwrap_or(default)
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn project_notes(
    events: &Value,
    start: f64,
    end: f64,
    sample_to_beat: impl Fn(u64) -> f64,
) -> Vec<Note> {
    notes_at(events, "sample")
        .into_iter()
        .filter_map(|note| {
            let from = sample_to_beat(note.start).max(start);
            let to = note.end.map(&sample_to_beat).unwrap_or(end).min(end);
            (from < end && to > start && to > from).then_some(Note {
                pitch: note.pitch,
                group: note.group,
                channel: note.channel,
                start: from,
                end: to,
                open: note.end.is_none(),
            })
        })
        .collect()
}

/// "plugin · patch file stem" of the evolve slot on `track`.
fn sounding(slots: &Value, track: &Value) -> Option<Sounding> {
    let slot = array(slots).iter().find(|slot| {
        slot["track"]
            .as_f64()
            .is_some_and(|t| Some(t) == track.as_f64())
    })?;
    let plugin = slot["plugin"].as_str()?;
    let label = match slot["patch"].as_str().map(std::path::Path::new) {
        Some(patch) => format!(
            "{plugin} · {}",
            patch
                .file_stem()
                .unwrap_or(patch.as_os_str())
                .to_string_lossy()
        ),
        None => plugin.to_owned(),
    };
    Some(Sounding {
        label,
        gain: number(&slot["gain"], 0.0) as f32,
        // `repl_extension_api::evolve::slot_state::RETIRING`.
        fading_out: slot["state"].as_f64() == Some(4.0),
    })
}

pub fn project(snapshot: &Value) -> View {
    project_with_recording(snapshot, &snapshot["recordingProgress"])
}

pub fn project_with_recording(snapshot: &Value, progress: &Value) -> View {
    let metadata = &snapshot["view"];
    let events = |index: usize, clip: &Value| {
        array(&metadata["tracks"][index]["clips"])
            .iter()
            .find(|c| c["clipId"] == clip["clipId"])
            .map_or(&Value::Null, |c| &c["events"])
    };
    build(snapshot, metadata, &events, &|clip| &clip["midi"], progress)
}

/// Sets what changes while playing: the transport and the evolve gains of `snapshot`.
pub(crate) fn refresh(view: &mut View, snapshot: &Value) {
    let state = &snapshot["state"];
    let sr = number(&snapshot["sampleRate"], 48000.0).max(1.0);
    let playhead = number(&state["playheadSamples"], 0.0) / sr;
    view.playing = state["isPlaying"] == true;
    view.playhead = view.clock.beat(playhead);
    view.tempo = view.clock.bpm(playhead);
    crate::arpeggio_clip::refresh(view, snapshot, sr);
    let tracks = array(&snapshot["tracks"]);
    let any_solo = tracks.iter().any(|track| track["mix"]["solo"] == true);
    for (shown, track) in view.tracks.iter_mut().zip(tracks) {
        shown.sounding = sounding(&snapshot["evolve"], &track["trackIndex"]);
        shown.admitted_to_mix = admitted_to_mix(track, any_solo);
    }
}

fn admitted_to_mix(track: &Value, any_solo: bool) -> bool {
    let mix = &track["mix"];
    mix["muted"] != true && (!any_solo || mix["solo"] == true) && mix["gain"].as_f64() != Some(0.0)
}

/// `snapshot` without `view` and the clips' MIDI. `metadata` holds the tempo map, and the
/// track ids when `snapshot`'s tracks lack them; `events` gives a clip's `view` events by
/// its track's index, and `midi` its MIDI.
pub(crate) fn build<'a>(
    snapshot: &'a Value,
    metadata: &'a Value,
    events: &dyn Fn(usize, &'a Value) -> &'a Value,
    midi: &dyn Fn(&'a Value) -> &'a Value,
    progress: &Value,
) -> View {
    let state = &snapshot["state"];
    let sr = number(&snapshot["sampleRate"], 48000.0).max(1.0);
    let clock = Clock::new(array(&metadata["tempos"]), number(&state["tempo"], 120.0));
    let looping = state["loopEnabled"] == true
        && number(&state["loopEndSamples"], 0.0) > number(&state["loopStartSamples"], 0.0);
    let loop_start = looping.then(|| clock.beat(number(&state["loopStartSamples"], 0.0) / sr));
    let loop_end = looping.then(|| clock.beat(number(&state["loopEndSamples"], 0.0) / sr));
    let playhead = clock.beat(number(&state["playheadSamples"], 0.0) / sr);
    let mut arpeggio = None;
    let mut tracks = Vec::new();
    let mut end: f64 = loop_end.unwrap_or(4.0);
    let snapshot_tracks = array(&snapshot["tracks"]);
    let any_solo = snapshot_tracks
        .iter()
        .any(|track| track["mix"]["solo"] == true);
    for (index, track) in snapshot_tracks.iter().enumerate() {
        let id = (track["trackId"].as_str())
            .or_else(|| metadata["tracks"][index]["trackId"].as_str())
            .unwrap_or("");
        let mut clips = Vec::new();
        for clip in array(&track["clips"]) {
            let position = number(&clip["positionSamples"], 0.0);
            let offset = number(&clip["sourceOffsetSamples"], 0.0);
            let duration = number(&clip["durationSamples"], 0.0);
            let start = clock.beat(position / sr);
            let end = clock.beat((position + duration) / sr);
            let events = events(index, clip);
            let sample_to_beat = |sample: u64| clock.beat((position + sample as f64 - offset) / sr);
            clips.push(Clip {
                label: clip["name"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| {
                        format!(
                            "{} {}",
                            clip["clipType"].as_str().unwrap_or(""),
                            clip["clipId"]
                        )
                    }),
                start,
                end,
                muted: clip["muted"] == true,
                audio: (clip["clipType"] == "audio").then(|| {
                    clock.audio(
                        clip["filepath"].as_str().unwrap_or_default().into(),
                        position / sr,
                        (position + duration) / sr,
                        offset / sr,
                    )
                }),
                notes: project_notes(events, start, end, sample_to_beat),
                events: project_events(events, midi(clip), start, end, sample_to_beat),
                stored: clip["clipId"]
                    .as_str()
                    .zip(integer(&midi(clip)["tickResolution"]))
                    .map(|(clip_id, tick_resolution)| Stored {
                        clip_id: clip_id.to_owned(),
                        tick_resolution,
                    }),
            });
        }
        clips.extend(crate::sequence_clip::clip(&snapshot["sequence"], track));
        let repeat = loop_start.zip(loop_end);
        let live =
            crate::arpeggio_clip::clip(&snapshot["arpeggio"], track, &clock, sr, playhead, repeat);
        if live.is_some() {
            arpeggio = Some(tracks.len());
        }
        clips.extend(live);
        let (plugins, plugins_serial) = crate::plugin_names::project(track);
        end = clips.iter().map(|c| c.end).fold(end, f64::max);
        let low = clips
            .iter()
            .flat_map(|c| &c.notes)
            .map(|n| n.pitch)
            .min()
            .unwrap_or(60)
            .saturating_sub(2);
        let high = clips
            .iter()
            .flat_map(|c| &c.notes)
            .map(|n| n.pitch)
            .max()
            .unwrap_or(71)
            .saturating_add(2)
            .min(127);
        // At least an octave, with the same physical semitone height in every track.
        let high = high.max(low.saturating_add(11)).min(127);
        let low = low.min(high.saturating_sub(11));
        tracks.push(Track {
            id: id.into(),
            index: number(&track["trackIndex"], index as f64) as usize,
            admitted_to_mix: admitted_to_mix(track, any_solo),
            plugins,
            plugins_serial,
            has_processing: array(&track["nodes"])
                .iter()
                .any(|node| node["nodeId"] != "builtin:track_gain"),
            sounding: sounding(&snapshot["evolve"], &track["trackIndex"]),
            clips,
            low,
            high,
        });
    }
    let mut signatures = vec![Signature {
        start: 0.0,
        numerator: 4,
        denominator: 4,
    }];
    for point in array(&metadata["signatures"]) {
        let numerator = number(&point["numerator"], 4.0).max(1.0) as u32;
        let denominator = number(&point["denominator"], 4.0).max(1.0) as u32;
        if signatures
            .last()
            .is_some_and(|s| s.numerator == numerator && s.denominator == denominator)
        {
            continue;
        }
        signatures.push(Signature {
            start: clock.beat(number(&point["seconds"], 0.0)),
            numerator,
            denominator,
        });
    }
    let pending = &snapshot["pendingRecording"];
    let recording =
        pending.is_object() && pending["filepath"].is_null() && progress["running"] == true;
    let mut latest_recording = snapshot["latestRecording"]["trackId"]
        .as_str()
        .zip(snapshot["latestRecording"]["filepath"].as_str())
        .map(|(track, path)| (track.to_owned(), path.to_owned()));
    if let Some(start) = pending["startSeconds"].as_f64() {
        let progress = if pending["filepath"].is_string() {
            pending
        } else {
            progress
        };
        if let Some(path) = progress["filepath"].as_str() {
            let frames = progress["frames"].as_u64().unwrap_or_default() as u32;
            let rate = number(&progress["sampleRate"], 0.0).max(1.0);
            let finish = start + f64::from(frames) / rate;
            let mut audio = clock.audio(path.into(), start, finish, 0.0);
            audio.live_frames = Some(frames);
            let id = path.to_owned();
            end = end.max(clock.beat(finish));
            latest_recording = Some((id.clone(), path.to_owned()));
            tracks.push(Track {
                id,
                index: array(&snapshot["tracks"]).len(),
                admitted_to_mix: false,
                plugins: Vec::new(),
                plugins_serial: false,
                has_processing: false,
                sounding: None,
                clips: vec![Clip {
                    label: String::new(),
                    start: clock.beat(start),
                    end: clock.beat(finish),
                    muted: false,
                    audio: Some(audio),
                    notes: Vec::new(),
                    events: Vec::new(),
                    stored: None,
                }],
                low: 0,
                high: 0,
            });
        }
    }
    View {
        recording,
        latest_recording,
        tracks,
        end: end.max(4.0),
        playing: state["isPlaying"] == true,
        loop_end,
        loop_start,
        playhead,
        tempo: clock.bpm(number(&state["playheadSamples"], 0.0) / sr),
        signatures,
        clock,
        arpeggio,
    }
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;
