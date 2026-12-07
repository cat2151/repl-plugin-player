//! The rows of an event list: the events of a track's unmuted MIDI clips by beat.
use repl_extension_api::clips::Event;
use std::collections::HashMap;
use timeline_view::projection::{Clip, Event as ClipEvent, View};

/// Each row's event and its clip, by beat; one beat keeps clip order.
pub(crate) fn rows<'a>(view: &'a View, track_id: &str) -> Vec<(&'a Clip, &'a ClipEvent)> {
    let track = view.tracks.iter().find(|track| track.id == track_id);
    let clips = track.into_iter().flat_map(|track| &track.clips);
    let mut rows: Vec<_> = clips
        .filter(|clip| !clip.muted && clip.audio.is_none())
        .flat_map(|clip| clip.events.iter().map(move |event| (clip, event)))
        .collect();
    rows.sort_by(|a, b| a.1.beat.total_cmp(&b.1.beat));
    rows
}

/// The rows as the pane is given them, each note-on with the row of its note-off.
pub fn events(view: &View, track_id: &str) -> Vec<Event> {
    let rows = rows(view, track_id);
    let key = |clip: &Clip, index: usize| (clip as *const Clip, index);
    let row_of: HashMap<_, _> = (rows.iter().enumerate())
        .map(|(row, (clip, event))| (key(clip, event.index), row))
        .collect();
    rows.iter()
        .map(|(clip, event)| Event {
            beat: event.beat,
            tick: event.tick,
            words: event.words.clone(),
            length: event.length,
            off: (event.off).and_then(|off| row_of.get(&key(clip, off)).copied()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// At 120 BPM and 48 kHz a beat is 24000 samples; 3/4 starts at 2 s, beat 4.
    #[test]
    fn events_of_unmuted_midi_clips_are_in_timeline_order_with_beat_and_tick() {
        let note_on = |pitch: u32| [0x4090_0000 | pitch << 8, 0xC800_0000];
        let note_off = |pitch: u32| [0x4080_0000 | pitch << 8, 0];
        let program = [0x40C0_0000, 0x0500_0000];
        let control = [0x40B0_0700, 0xC800_0000];
        let first = [
            (0, program),
            (0, control),
            (0, note_on(60)),
            (12000, note_off(60)),
            (120000, note_on(64)),
        ];
        let view_events = |events: &[(u32, [u32; 2])]| -> Vec<serde_json::Value> {
            let event = |(sample, words): &(u32, [u32; 2])| json!({"sample":sample,"words":words});
            events.iter().map(event).collect()
        };
        let midi_events: Vec<_> = (first.iter().zip([0, 0, 0, 240, 2400]))
            .map(|((_, words), tick)| json!({"tick":tick,"words":words}))
            .collect();
        let clip = |id: &str, position: u32, duration: u32, muted: bool| {
            json!({"clipId":id,"clipType":"midi","positionSamples":position,
                "durationSamples":duration,"sourceOffsetSamples":0,"muted":muted})
        };
        let mut first_clip = clip("track_0::clip_1", 0, 192000, false);
        first_clip["midi"] = json!({"tickResolution":480,"events":midi_events});
        let later = [
            (0, note_on(62)),
            (48000, note_off(62)),
            (48000, note_on(65)),
        ];
        let snapshot = json!({"sampleRate":48000,"state":{"tempo":120},
            "tracks":[{"trackIndex":0,"nodes":[],"clips":[first_clip,
                clip("track_0::clip_2", 0, 192000, true),
                clip("track_0::clip_3", 48000, 48000, false)]}],
            "view":{"tempos":[],"signatures":[
                {"seconds":0,"numerator":4,"denominator":4},
                {"seconds":0,"numerator":4,"denominator":4},
                {"seconds":2,"numerator":3,"denominator":4}],
                "tracks":[{"trackId":"t0","clips":[
                    {"clipId":"track_0::clip_1","events":view_events(&first)},
                    {"clipId":"track_0::clip_2","events":view_events(&[(0, note_on(67))])},
                    {"clipId":"track_0::clip_3","events":view_events(&later)}]}]}});
        let view = timeline_view::projection::project(&snapshot);

        let rows: Vec<_> = events(&view, "t0")
            .into_iter()
            .map(|event| (event.beat, event.tick, event.words, event.length))
            .collect();
        assert_eq!(
            rows,
            [
                (0.0, Some(0), program.to_vec(), None),
                (0.0, Some(0), control.to_vec(), None),
                (0.0, Some(0), note_on(60).to_vec(), Some(0.5)),
                (0.5, Some(240), note_off(60).to_vec(), None),
                (2.0, None, note_on(62).to_vec(), Some(2.0)),
                (4.0, None, note_off(62).to_vec(), None),
                (5.0, Some(2400), note_on(64).to_vec(), Some(3.0)),
            ]
        );
        // Each note-on names its note-off's row, in its own clip.
        let offs: Vec<_> = events(&view, "t0").iter().map(|e| e.off).collect();
        assert_eq!(offs, [None, None, Some(3), None, Some(5), None, None]);
    }
}
