//! The Song on the timeline: one clip per placement, written at the timeline's tempo. Only
//! the clips written here are removed when the Song is written again.
use super::super::Editor;
use crate::resources::Source;
use serde_json::{json, Value};

static WRITE: Source = Source::new("src/song-write.js", include_str!("../../song-write.js"));

const STAGE: &str = "Song";

/// The Song's clips on the timeline and the tempo they were written at.
pub(in crate::gui) struct Written {
    pub(in crate::gui) clip_ids: Vec<String>,
    tempo: f64,
}

#[cfg(test)]
impl Written {
    pub(in crate::gui) fn empty() -> Self {
        Self {
            clip_ids: Vec::new(),
            tempo: 120.0,
        }
    }
}

impl Editor {
    /// Writes the Song in place of the audition and plays it from the start.
    pub(in crate::gui) fn play_song(&mut self) {
        // The audition's last edits reach its pattern before its clip goes.
        self.refresh_timeline();
        self.write_song(true);
        self.refresh_timeline();
    }

    /// Writes the Song again when it is on the timeline, after a placement changed.
    pub(super) fn rewrite_song(&mut self) {
        if self.pattern_song.song.is_some() {
            self.write_song(false);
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
        if song.song.is_some() || song.audition.is_some() {
            // Writing an empty Song removes the audition and the Song clips.
            song.collection = Default::default();
            self.write_song(false);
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
            self.write_song(false);
        }
    }

    fn tempo_and_rate(&self) -> Option<(f64, f64)> {
        let light = &self.timeline.as_ref()?.light;
        Some((
            light["state"]["tempo"].as_f64()?,
            light["sampleRate"].as_f64()?,
        ))
    }

    fn write_song(&mut self, play: bool) {
        let Some((tempo, rate)) = self.tempo_and_rate() else {
            self.error(STAGE, "No tempo in the timeline".into());
            return;
        };
        let samples = |ticks| pattern_song::samples(ticks, tempo, rate);
        let rendered = self.pattern_song.collection.render();
        let clips: Vec<Value> = (rendered.iter())
            .map(|r| {
                let mut events: Vec<Value> = (r.events.iter())
                    .map(|e| json!({"tick": e.tick, "words": e.words}))
                    .collect();
                // Keeps the clip a pattern long, as the audition clip is.
                events.push(json!({"tick": r.length_ticks, "words": [0]}));
                json!({"trackId": r.track_id, "positionSamples": samples(r.start_tick),
                    "durationSamples": samples(r.length_ticks), "events": events})
            })
            .collect();
        let end = (rendered.iter())
            .map(|r| r.start_tick + r.length_ticks)
            .max()
            .unwrap_or(0);
        let song = &self.pattern_song;
        let remove: Vec<&str> = (song.song.iter().flat_map(|s| &s.clip_ids))
            .chain(song.audition.iter().map(|a| &a.clip_id))
            .map(String::as_str)
            .collect();
        let args = json!({"clips": clips, "remove": remove, "tempo": tempo,
            "loopSamples": samples(end), "play": play});
        let result = self.eval_with_remove(&WRITE, &args, STAGE);
        let written = result.and_then(|output| {
            serde_json::from_str::<Vec<String>>(&output).map_err(|e| format!("{e}: {output}"))
        });
        match written {
            Ok(clip_ids) => {
                self.pattern_song.song = Some(Written { clip_ids, tempo });
                self.pattern_song.audition = None;
            }
            Err(error) => self.error(STAGE, error),
        }
    }
}
