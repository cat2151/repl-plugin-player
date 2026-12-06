use super::*;
use serde_json::json;

#[test]
fn a_pane_whose_track_id_is_gone_takes_the_track_at_its_position() {
    let key = ("builtin/note-flow".to_owned(), Some("bass".to_owned()));
    let mut before = ClipPanes::default();
    before.apply_request(key.0.clone(), "bass".into(), "track_1".into());
    before.follow_places(&["track_0".into(), "track_1".into()]);
    assert_eq!(before.saved, HashMap::from([(key.clone(), 1)]));

    let mut after = ClipPanes {
        saved: before.saved,
        ..ClipPanes::default()
    };
    after.follow_places(&["track_6".into()]);
    assert_eq!(after.track(&key), None);
    after.follow_places(&["track_6".into(), "track_7".into()]);
    assert_eq!(after.track(&key), Some("track_7"));
}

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
    let view = crate::timeline::projection::project(&snapshot);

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
    let signatures: Vec<_> = signatures(Some(&view))
        .into_iter()
        .map(|s| (s.start, s.numerator, s.denominator))
        .collect();
    assert_eq!(signatures, [(0.0, 4, 4), (4.0, 3, 4)]);
}
