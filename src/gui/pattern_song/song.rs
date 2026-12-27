//! The Song on the timeline: one clip per placement, written at the timeline's tempo. Only
//! the clips written here are removed when the Song is written again. An edit of one clip
//! goes into its pattern and the other clips of that pattern (ADR 0065). A Scene is written in
//! the Song's place the same way, one clip per cell, and loops whole.
use super::super::Editor;
use crate::resources::Source;
use serde_json::json;

static WRITE: Source = Source::new("src/song-write.js", include_str!("../../song-write.js"));
static COPY: Source = Source::new("src/song-copy.js", include_str!("../../song-copy.js"));

pub(super) const STAGE: &str = "Song";

impl Editor {
    /// Writes the Song in place of the audition and plays it from the one-based `measure`.
    pub(super) fn play_song(&mut self, measure: u32) {
        // The audition's last edits reach its pattern before its clip goes.
        self.refresh_timeline();
        let tick = u64::from(measure.max(1) - 1) * pattern_song::MEASURE_TICKS;
        self.write_song(Some(tick));
        self.refresh_timeline();
    }

    /// Writes the Scene in place of the audition and the Song, and loops it from its start.
    pub(super) fn play_scene(&mut self, scene: u64) {
        // The audition's last edits reach its pattern before its clip goes.
        self.refresh_timeline();
        self.write_scene(scene, Some(0));
        self.refresh_timeline();
    }

    /// Writes the Song or the Scene again when it is on the timeline, after a placement or a
    /// pattern changed.
    pub(super) fn rewrite_song(&mut self) {
        if self.pattern_song.state.song.is_some() {
            self.write_again();
            self.refresh_timeline();
        }
    }

    /// Writes again what is on the timeline: the Scene it holds, or the Song. Editing the Song
    /// does not put the Song in place of a Scene.
    fn write_again(&mut self) {
        match self.pattern_song.state.song.as_ref().and_then(|s| s.scene) {
            Some(scene) => self.write_scene(scene, None),
            None => self.write_song(None),
        }
    }

    /// Takes the patterns and Song a script sent, and removes the clips the ones before had on
    /// the timeline. The new Song stays off the timeline until `▶`, as a dropped one does:
    /// a Song clip at the start of a track would be what the step sequencer edits. The first
    /// pattern is opened, as `+` does: auditioned and shown in the Pattern Sequencers.
    pub(super) fn replace_requested_pattern_song(&mut self) {
        let Some(collection) = super::requests::take_collection() else {
            return;
        };
        let state = &mut self.pattern_song.state;
        // The measures repeated belong to the Song before.
        state.repeat = None;
        if state.song.is_some() || state.audition.is_some() {
            // Writing an empty Song removes the audition and the Song clips.
            state.collection = Default::default();
            self.write_song(None);
            self.pattern_song.state.song = None;
        }
        let first = collection.patterns.first().map(|p| p.id);
        self.pattern_song.state.collection = collection;
        // A pattern id of the patterns before may name another pattern now.
        self.pattern_song.sequencers.shown = None;
        match first {
            Some(pattern) => self.open_pattern(pattern),
            None => self.refresh_timeline(),
        }
    }

    /// Takes the patterns and Song restored from a project just loaded. Unlike `replace`, no
    /// clip is removed (the load replaced the timeline) and no pattern is auditioned: the
    /// project's clips stay until the first audition or `▶`, so a project opened and saved
    /// unchanged keeps the clips its bundled SMF was checked against.
    pub(super) fn restore_requested_pattern_song(&mut self) {
        let Some((collection, exported)) = super::requests::take_restored() else {
            return;
        };
        let state = &mut self.pattern_song.state;
        state.repeat = None;
        state.song = None;
        state.audition = None;
        state.collection = collection;
        state.exported = exported;
        self.pattern_song.sequencers.shown = None;
        self.refresh_timeline();
    }

    /// Writes the Song or the Scene again when the tempo moved since it was written; called
    /// after a read.
    pub(super) fn follow_song_tempo(&mut self) {
        let (Some(song), Some((tempo, _))) = (&self.pattern_song.state.song, self.tempo_and_rate())
        else {
            return;
        };
        if song.tempo != tempo {
            self.write_again();
        }
    }

    fn tempo_and_rate(&self) -> Option<(f64, f64)> {
        let light = &self.timeline.as_ref()?.light;
        Some((
            light["state"]["tempo"].as_f64()?,
            light["sampleRate"].as_f64()?,
        ))
    }

    /// Loops the whole Song in place of its repeated measures, or the whole Scene, while it is
    /// on the timeline; its clips stay as they are, and it plays on where it is.
    pub(super) fn loop_whole_song(&mut self) {
        let (Some((start, end)), Some((tempo, rate))) = (
            self.pattern_song.state.written_loop(),
            self.tempo_and_rate(),
        ) else {
            return;
        };
        let seconds = |ticks| pattern_song::samples(ticks, tempo, rate) as f64 / rate;
        let range = (end > start).then(|| (seconds(start), seconds(end)));
        self.set_loop(range, STAGE);
    }

    /// Writes the Song, and plays it from `play`, a tick of the Song, when given.
    fn write_song(&mut self, play: Option<u64>) {
        let Some((tempo, rate)) = self.tempo_and_rate() else {
            self.error(STAGE, "No tempo in the timeline".into());
            return;
        };
        let state = &self.pattern_song.state;
        let rendered = state.collection.render();
        let args = state.song_args(&rendered, play, tempo, rate);
        self.write(&args, &rendered, tempo, None);
    }

    /// Writes the Scene `scene`, and plays it from `play`, a tick of the Scene, when given.
    fn write_scene(&mut self, scene: u64, play: Option<u64>) {
        let Some((tempo, rate)) = self.tempo_and_rate() else {
            self.error(STAGE, "No tempo in the timeline".into());
            return;
        };
        let state = &self.pattern_song.state;
        let rendered = state.collection.render_scene(scene);
        if let Some(args) = state.scene_args(scene, &rendered, play, tempo, rate) {
            self.write(&args, &rendered, tempo, Some(scene));
        }
    }

    /// Runs `song-write.js` with `args`, the clips of `rendered`, and keeps the clips it made.
    fn write(
        &mut self,
        args: &serde_json::Value,
        rendered: &[pattern_song::Rendered],
        tempo: f64,
        scene: Option<u64>,
    ) {
        let result = self.eval_with_remove(&WRITE, args, STAGE);
        let written = result.and_then(|output| {
            serde_json::from_str::<Vec<String>>(&output).map_err(|e| format!("{e}: {output}"))
        });
        match written {
            Ok(clip_ids) => (self.pattern_song.state).wrote_song(clip_ids, rendered, tempo, scene),
            Err(error) => self.error(STAGE, error),
        }
    }

    /// Takes a Song clip's changed events into its pattern, and gives them to the clips of the
    /// pattern's other placements; called after a read. The clip edited keeps its id.
    pub(super) fn write_back_song(&mut self) {
        let Some(snapshot) = &self.timeline else {
            return;
        };
        let edited = (self.pattern_song.state).write_back_song(&snapshot.heavy.clips);
        if !edited.is_empty() {
            self.copy_to_placements(&edited);
        }
    }

    /// Writes each pattern of `edited` into its Song clips but the one edited.
    fn copy_to_placements(&mut self, edited: &[(u64, String)]) {
        let (Some((_, rate)), Some(snapshot)) = (self.tempo_and_rate(), &self.timeline) else {
            return;
        };
        let clips = (self.pattern_song.state).copy_clips(edited, &snapshot.heavy.clips, rate);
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
