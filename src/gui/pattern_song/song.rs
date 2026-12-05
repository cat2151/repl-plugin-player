//! The Song on the timeline: one clip per placement, written at the timeline's tempo. Only
//! the clips written here are removed when the Song is written again. An edit of one clip
//! goes into its pattern and the other clips of that pattern (ADR 0065).
use super::super::Editor;
use crate::{resources::Source, timeline::snapshot::ClipData};
use serde_json::{json, Value};
use std::sync::Arc;

static WRITE: Source = Source::new("src/song-write.js", include_str!("../../song-write.js"));
static COPY: Source = Source::new("src/song-copy.js", include_str!("../../song-copy.js"));

pub(super) const STAGE: &str = "Song";

/// The Song's clips on the timeline and the tempo they were written at.
pub(in crate::gui) struct Written {
    pub(in crate::gui) clips: Vec<SongClip>,
    tempo: f64,
}

/// The clip of one placement of `pattern`.
pub(in crate::gui) struct SongClip {
    pub(in crate::gui) id: String,
    pattern: u64,
    /// The clip's events when they were last compared with the pattern.
    seen: Option<Arc<ClipData>>,
}

#[cfg(test)]
impl Written {
    pub(in crate::gui) fn empty() -> Self {
        Self {
            clips: Vec::new(),
            tempo: 120.0,
        }
    }
}

impl Editor {
    /// Writes the Song in place of the audition and plays it from the one-based `measure`.
    pub(in crate::gui) fn play_song(&mut self, measure: u32) {
        // The audition's last edits reach its pattern before its clip goes.
        self.refresh_timeline();
        let tick = u64::from(measure.max(1) - 1) * pattern_song::MEASURE_TICKS;
        self.write_song(Some(tick));
        self.refresh_timeline();
    }

    /// Writes the Song again when it is on the timeline, after a placement changed.
    pub(super) fn rewrite_song(&mut self) {
        if self.pattern_song.song.is_some() {
            self.write_song(None);
            self.refresh_timeline();
        }
    }

    /// Takes the patterns and Song a script sent, and removes the clips the ones before had on
    /// the timeline. The new Song stays off the timeline until `▶`, as a dropped one does:
    /// a Song clip at the start of a track would be what the step sequencer edits. The first
    /// pattern is auditioned, as `+` does, so a step sequencer opened after has its clip.
    pub(in crate::gui) fn replace_requested_pattern_song(&mut self) {
        let Some(collection) = crate::script_ui::take_pattern_song() else {
            return;
        };
        let song = &mut self.pattern_song;
        // The measures repeated belong to the Song before.
        song.repeat = None;
        if song.song.is_some() || song.audition.is_some() {
            // Writing an empty Song removes the audition and the Song clips.
            song.collection = Default::default();
            self.write_song(None);
            self.pattern_song.song = None;
        }
        let first = collection.patterns.first().map(|p| p.id);
        self.pattern_song.collection = collection;
        match first {
            Some(pattern) => self.audition(pattern),
            None => self.refresh_timeline(),
        }
    }

    /// Writes the Song again when the tempo moved since it was written; called after a read.
    pub(in crate::gui) fn follow_song_tempo(&mut self) {
        let (Some(song), Some((tempo, _))) = (&self.pattern_song.song, self.tempo_and_rate())
        else {
            return;
        };
        if song.tempo != tempo {
            self.write_song(None);
        }
    }

    fn tempo_and_rate(&self) -> Option<(f64, f64)> {
        let light = &self.timeline.as_ref()?.light;
        Some((
            light["state"]["tempo"].as_f64()?,
            light["sampleRate"].as_f64()?,
        ))
    }

    /// Loops the whole Song in place of its repeated measures, while it is on the timeline;
    /// its clips stay as they are, and it plays on where it is.
    pub(super) fn loop_whole_song(&mut self) {
        let (Some(_), Some((tempo, rate))) = (&self.pattern_song.song, self.tempo_and_rate())
        else {
            return;
        };
        let (start, end) = self.loop_ticks(&self.pattern_song.collection.render());
        let seconds = |ticks| pattern_song::samples(ticks, tempo, rate) as f64 / rate;
        let range = (end > start).then(|| (seconds(start), seconds(end)));
        self.set_loop(range, STAGE);
    }

    /// The ticks the Song loops: its repeated measures, or the whole of `rendered`.
    fn loop_ticks(&self, rendered: &[pattern_song::Rendered]) -> (u64, u64) {
        if let Some((a, b)) = self.pattern_song.repeat {
            let measure = |m: u32| u64::from(m) * pattern_song::MEASURE_TICKS;
            return (measure(a - 1), measure(b));
        }
        let end = (rendered.iter())
            .map(|r| r.start_tick + r.length_ticks)
            .max()
            .unwrap_or(0);
        (0, end)
    }

    /// Writes the Song, and plays it from `play`, a tick of the Song, when given.
    fn write_song(&mut self, play: Option<u64>) {
        let Some((tempo, rate)) = self.tempo_and_rate() else {
            self.error(STAGE, "No tempo in the timeline".into());
            return;
        };
        let samples = |ticks| pattern_song::samples(ticks, tempo, rate);
        let rendered = self.pattern_song.collection.render();
        let clips: Vec<Value> = (rendered.iter())
            .map(|r| {
                let events = super::clip_json(&r.events, r.length_ticks);
                json!({"trackId": r.track_id, "positionSamples": samples(r.start_tick),
                    "durationSamples": samples(r.length_ticks), "events": events})
            })
            .collect();
        let (start, end) = self.loop_ticks(&rendered);
        let song = &self.pattern_song;
        let remove: Vec<&str> = (song.song.iter().flat_map(|s| &s.clips))
            .map(|c| &c.id)
            .chain(song.audition.iter().map(|a| &a.clip_id))
            .map(String::as_str)
            .collect();
        let play = play.map(|tick| samples(tick) as f64 / rate);
        let args = json!({"clips": clips, "remove": remove, "tempo": tempo,
            "loop": [samples(start), samples(end)], "play": play});
        let result = self.eval_with_remove(&WRITE, &args, STAGE);
        let written = result.and_then(|output| {
            serde_json::from_str::<Vec<String>>(&output).map_err(|e| format!("{e}: {output}"))
        });
        match written {
            Ok(clip_ids) => {
                let clips = (clip_ids.into_iter().zip(&rendered))
                    .map(|(id, r)| SongClip {
                        id,
                        pattern: r.pattern,
                        seen: None,
                    })
                    .collect();
                self.pattern_song.song = Some(Written { clips, tempo });
                self.pattern_song.audition = None;
            }
            Err(error) => self.error(STAGE, error),
        }
    }

    /// Takes a Song clip's changed events into its pattern, and gives them to the clips of the
    /// pattern's other placements; called after a read. The clip edited keeps its id.
    pub(in crate::gui) fn write_back_song(&mut self) {
        let (Some(song), Some(snapshot)) = (&mut self.pattern_song.song, &self.timeline) else {
            return;
        };
        let collection = &mut self.pattern_song.collection;
        // The pattern each edited clip changed, and that clip.
        let mut edited: Vec<(u64, String)> = Vec::new();
        for clip in &mut song.clips {
            // An undo can take back a clip's creation.
            let Some(data) = snapshot.heavy.clips.get(&clip.id) else {
                continue;
            };
            if clip
                .seen
                .as_ref()
                .is_some_and(|seen| Arc::ptr_eq(seen, data))
            {
                continue;
            }
            clip.seen = Some(data.clone());
            if edited.iter().any(|(pattern, _)| *pattern == clip.pattern) {
                continue;
            }
            let Some(pattern) = collection.pattern(clip.pattern) else {
                continue;
            };
            let events = pattern_song::from_clip(&super::clip_events(&data.midi), pattern.length());
            // A whole read makes new `Arc`s of unchanged clips; `set_events` ignores those.
            if collection.set_events(clip.pattern, events) == Ok(true) {
                edited.push((clip.pattern, clip.id.clone()));
            }
        }
        if !edited.is_empty() {
            self.copy_to_placements(&edited);
        }
    }

    /// Writes each pattern of `edited` into its Song clips but the one edited.
    fn copy_to_placements(&mut self, edited: &[(u64, String)]) {
        let (Some(song), Some((_, rate)), Some(snapshot)) = (
            &self.pattern_song.song,
            self.tempo_and_rate(),
            &self.timeline,
        ) else {
            return;
        };
        let collection = &self.pattern_song.collection;
        let clips: Vec<Value> = (song.clips.iter())
            // An undo can take back a clip's creation.
            .filter(|clip| snapshot.heavy.clips.contains_key(&clip.id))
            .filter_map(|clip| {
                let (_, source) = edited.iter().find(|(p, _)| *p == clip.pattern)?;
                let pattern = collection
                    .pattern(clip.pattern)
                    .filter(|_| *source != clip.id)?;
                let events = super::clip_json(&pattern.events, pattern.length());
                let duration = pattern_song::samples(pattern.length(), song.tempo, rate);
                Some(json!({"trackId": pattern.container, "clipId": clip.id,
                    "events": events, "durationSamples": duration}))
            })
            .collect();
        if clips.is_empty() {
            return;
        }
        let result = (self.control.as_mut())
            .ok_or_else(|| crate::i18n::t("m061").to_owned())
            .and_then(|control| {
                let script = COPY.text()?;
                control.eval(&format!("({script})({})", json!({"clips": clips})), STAGE)
            });
        if let Err(error) = result {
            self.error(STAGE, error);
        }
    }
}
