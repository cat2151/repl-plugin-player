//! What the Pattern list and Song hold between frames: the patterns, the pattern looping
//! alone and the Song's clips on the timeline. Each timeline read takes the edits made in
//! those clips back into their patterns; what is written to the timeline is built here as
//! JSON, and the app runs it and reports the clips it made.
use crate::{
    clip_events, clip_json, error_key, from_clip, playing, samples, Collection, Edit, Error,
    Playing, Rendered, Sounding, MEASURE_TICKS,
};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc};
use timeline_view::snapshot::ClipData;

/// The timeline's MIDI clips by id, as `Heavy::clips` holds them.
pub type Clips = HashMap<String, Arc<ClipData>>;

pub struct State {
    pub collection: Collection,
    pub audition: Option<Audition>,
    /// The clips the Song wrote, while they are on the timeline.
    pub song: Option<Written>,
    /// The locale key of why the Song's last place, move or removal failed.
    pub error: Option<&'static str>,
    /// The one-based measures the Song repeats, both included, in place of the whole Song.
    pub repeat: Option<(u32, u32)>,
    /// The clips of a loaded project the patterns were restored from. They sound what the
    /// Song sounds, so the first audition or Song written takes them off the timeline.
    pub exported: Vec<String>,
}

impl Default for State {
    /// One lane, so a first drop needs no `+`.
    fn default() -> Self {
        let mut collection = Collection::default();
        collection.add_lane();
        Self {
            collection,
            audition: None,
            song: None,
            error: None,
            repeat: None,
            exported: Vec::new(),
        }
    }
}

/// The pattern looping now and its clip.
pub struct Audition {
    pub pattern: u64,
    pub clip_id: String,
    /// The clip's events when they were last taken back.
    seen: Option<Arc<ClipData>>,
}

/// The Song's clips on the timeline, or a Scene's, and the tempo they were written at.
pub struct Written {
    pub clips: Vec<SongClip>,
    pub tempo: f64,
    /// The Scene the clips are of; `None` for the Song.
    pub scene: Option<u64>,
}

/// The clip of one placement of `pattern`.
pub struct SongClip {
    pub id: String,
    pub pattern: u64,
    /// The clip's events when they were last compared with the pattern.
    seen: Option<Arc<ClipData>>,
}

impl State {
    /// What sounds at the timeline's `tick`.
    pub fn playing(&self, tick: u64) -> Playing {
        playing(&self.collection, self.sounding(), tick)
    }

    pub fn sounding(&self) -> Sounding {
        match (&self.audition, &self.song) {
            (Some(audition), _) => Sounding::Audition(audition.pattern),
            (
                None,
                Some(Written {
                    scene: Some(id), ..
                }),
            ) => Sounding::Scene(*id),
            (None, Some(_)) => Sounding::Song,
            (None, None) => Sounding::Nothing,
        }
    }

    /// Takes the audition clip's events back into its pattern when `clips` changed them.
    pub fn write_back_audition(&mut self, clips: &Clips) {
        let Some(audition) = &mut self.audition else {
            return;
        };
        let Some(clip) = clips.get(&audition.clip_id) else {
            // An undo can take back the clip's creation.
            self.audition = None;
            return;
        };
        if (audition.seen.as_ref()).is_some_and(|seen| Arc::ptr_eq(seen, clip)) {
            return;
        }
        audition.seen = Some(clip.clone());
        let Some(pattern) = self.collection.pattern(audition.pattern) else {
            return;
        };
        let events = from_clip(&clip_events(&clip.midi), pattern.length());
        // A whole read makes new `Arc`s of unchanged clips; `set_events` ignores those.
        let _ = self.collection.set_events(audition.pattern, events);
    }

    /// Takes each Song clip's changed events in `clips` into its pattern. The pattern each
    /// edited clip changed, and that clip; a pattern's later clips are not read again.
    pub fn write_back_song(&mut self, clips: &Clips) -> Vec<(u64, String)> {
        let Some(song) = &mut self.song else {
            return Vec::new();
        };
        let mut edited: Vec<(u64, String)> = Vec::new();
        for clip in &mut song.clips {
            // An undo can take back a clip's creation.
            let Some(data) = clips.get(&clip.id) else {
                continue;
            };
            if (clip.seen.as_ref()).is_some_and(|seen| Arc::ptr_eq(seen, data)) {
                continue;
            }
            clip.seen = Some(data.clone());
            if edited.iter().any(|(pattern, _)| *pattern == clip.pattern) {
                continue;
            }
            let Some(pattern) = self.collection.pattern(clip.pattern) else {
                continue;
            };
            let events = from_clip(&clip_events(&data.midi), pattern.length());
            // A whole read makes new `Arc`s of unchanged clips; `set_events` ignores those.
            if self.collection.set_events(clip.pattern, events) == Ok(true) {
                edited.push((clip.pattern, clip.id.clone()));
            }
        }
        edited
    }

    /// `song-copy.js`'s clips: each pattern of `edited` for its Song clips in `clips` but the
    /// one edited, at `rate`.
    pub fn copy_clips(&self, edited: &[(u64, String)], clips: &Clips, rate: f64) -> Vec<Value> {
        let Some(song) = &self.song else {
            return Vec::new();
        };
        (song.clips.iter())
            // An undo can take back a clip's creation.
            .filter(|clip| clips.contains_key(&clip.id))
            .filter_map(|clip| {
                let (_, source) = edited.iter().find(|(p, _)| *p == clip.pattern)?;
                let pattern =
                    (self.collection.pattern(clip.pattern)).filter(|_| *source != clip.id)?;
                let events = clip_json(&pattern.events, pattern.length());
                let duration = samples(pattern.length(), song.tempo, rate);
                Some(json!({"trackId": pattern.container, "clipId": clip.id,
                    "events": events, "durationSamples": duration}))
            })
            .collect()
    }

    /// `pattern-audition.js`'s args to loop `pattern` alone, in place of the audition and the
    /// Song clips.
    pub fn audition_args(&self, pattern: u64) -> Option<Value> {
        let p = self.collection.pattern(pattern)?;
        let events = clip_json(&p.events, p.length());
        let song = self.song.iter().flat_map(|s| &s.clips);
        let remove: Vec<&str> = (self.audition.iter())
            .map(|a| a.clip_id.as_str())
            .chain(song.map(|c| c.id.as_str()))
            .chain(self.exported.iter().map(String::as_str))
            .collect();
        Some(
            json!({"trackId": p.container, "events": events, "ticks": p.length(),
            "remove": remove}),
        )
    }

    /// `pattern` loops alone as `clip_id`; the Song's clips are gone.
    pub fn auditioned(&mut self, pattern: u64, clip_id: String) {
        self.audition = Some(Audition {
            pattern,
            clip_id,
            seen: None,
        });
        self.song = None;
        self.exported.clear();
    }

    /// The ticks the Song loops: its repeated measures, or the whole of `rendered`.
    pub fn loop_ticks(&self, rendered: &[Rendered]) -> (u64, u64) {
        if let Some((a, b)) = self.repeat {
            let measure = |m: u32| u64::from(m) * MEASURE_TICKS;
            return (measure(a - 1), measure(b));
        }
        let end = (rendered.iter())
            .map(|r| r.start_tick + r.length_ticks)
            .max()
            .unwrap_or(0);
        (0, end)
    }

    /// The ticks the Song or the Scene on the timeline loops: a Scene the whole of it.
    pub fn written_loop(&self) -> Option<(u64, u64)> {
        match self.song.as_ref()?.scene {
            Some(id) => Some((0, self.collection.scene(id)?.length())),
            None => Some(self.loop_ticks(&self.collection.render())),
        }
    }

    /// `song-write.js`'s args to write `rendered` at `tempo` and `rate` in place of the
    /// audition and the Song clips, and play it from `play`, a tick of the Song, when given.
    pub fn song_args(
        &self,
        rendered: &[Rendered],
        play: Option<u64>,
        tempo: f64,
        rate: f64,
    ) -> Value {
        self.write_args(rendered, self.loop_ticks(rendered), play, tempo, rate)
    }

    /// `song-write.js`'s args to write the Scene `rendered` from, as [`State::song_args`] does
    /// the Song's, looping the whole Scene; `None` for an unknown Scene.
    pub fn scene_args(
        &self,
        scene: u64,
        rendered: &[Rendered],
        play: Option<u64>,
        tempo: f64,
        rate: f64,
    ) -> Option<Value> {
        let length = self.collection.scene(scene)?.length();
        Some(self.write_args(rendered, (0, length), play, tempo, rate))
    }

    fn write_args(
        &self,
        rendered: &[Rendered],
        (start, end): (u64, u64),
        play: Option<u64>,
        tempo: f64,
        rate: f64,
    ) -> Value {
        let samples = |ticks| samples(ticks, tempo, rate);
        let clips: Vec<Value> = (rendered.iter())
            .map(|r| {
                let events = clip_json(&r.events, r.length_ticks);
                json!({"trackId": r.track_id, "positionSamples": samples(r.start_tick),
                    "durationSamples": samples(r.length_ticks), "events": events})
            })
            .collect();
        let remove: Vec<&str> = (self.song.iter().flat_map(|s| &s.clips))
            .map(|c| &c.id)
            .chain(self.audition.iter().map(|a| &a.clip_id))
            .chain(&self.exported)
            .map(String::as_str)
            .collect();
        let play = play.map(|tick| samples(tick) as f64 / rate);
        json!({"clips": clips, "remove": remove, "tempo": tempo,
            "loop": [samples(start), samples(end)], "play": play})
    }

    /// The Song, or the Scene `scene`, is on the timeline as `clip_ids`, one per clip of
    /// `rendered`, at `tempo`; the audition is gone.
    pub fn wrote_song(
        &mut self,
        clip_ids: Vec<String>,
        rendered: &[Rendered],
        tempo: f64,
        scene: Option<u64>,
    ) {
        let clips = (clip_ids.into_iter().zip(rendered))
            .map(|(id, r)| SongClip {
                id,
                pattern: r.pattern,
                seen: None,
            })
            .collect();
        self.song = Some(Written {
            clips,
            tempo,
            scene,
        });
        self.audition = None;
        self.exported.clear();
    }

    /// Keeps why a Song edit failed for the Song pane to show, or forgets it when one
    /// succeeds. Whether the edit changed the Song.
    pub fn song_result(&mut self, result: Result<bool, Error>, edit: Edit) -> bool {
        self.error = result.as_ref().err().map(|&error| error_key(edit, error));
        result == Ok(true)
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
