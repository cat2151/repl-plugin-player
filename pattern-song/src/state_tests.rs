use super::*;
use crate::{first_note, Event};

/// A clip whose MIDI holds `events`.
fn clip(events: &[Event]) -> Arc<ClipData> {
    let events: Vec<Value> = (events.iter())
        .map(|e| json!({"tick": e.tick, "words": e.words}))
        .collect();
    Arc::new(ClipData {
        events: Value::Null,
        midi: json!({"tickResolution": 480, "events": events}),
    })
}

/// A Song of one empty pattern placed at measures 1 and 3, written as clips `a` and `b`.
fn song() -> (State, u64) {
    let mut state = State::default();
    let lane = state.collection.lanes[0].id;
    let pattern = state.collection.create_pattern("t");
    state.collection.place(lane, 1, pattern).unwrap();
    state.collection.place(lane, 3, pattern).unwrap();
    let rendered = state.collection.render();
    state.wrote_song(vec!["a".into(), "b".into()], &rendered, 120.0, None);
    (state, pattern)
}

fn events(state: &State, pattern: u64) -> Vec<Event> {
    state.collection.pattern(pattern).unwrap().events.clone()
}

#[test]
fn an_unchanged_song_clip_does_not_write_its_pattern_again() {
    let (mut state, pattern) = song();
    let clips: Clips = [("a".to_owned(), clip(&first_note()))].into();
    assert_eq!(state.write_back_song(&clips), [(pattern, "a".to_owned())]);
    state.collection.set_events(pattern, Vec::new()).unwrap();
    assert_eq!(state.write_back_song(&clips), []);
    assert_eq!(events(&state, pattern), []);
}

#[test]
fn the_second_changed_clip_of_a_pattern_is_skipped() {
    let (mut state, pattern) = song();
    let late = vec![Event {
        tick: 480,
        ..first_note()[0].clone()
    }];
    let clips: Clips = [
        ("a".to_owned(), clip(&first_note())),
        ("b".to_owned(), clip(&late)),
    ]
    .into();
    assert_eq!(state.write_back_song(&clips), [(pattern, "a".to_owned())]);
    let length = state.collection.pattern(pattern).unwrap().length();
    let taken = from_clip(&clip_events(&clips["a"].midi), length);
    assert_eq!(events(&state, pattern), taken);
}

#[test]
fn an_edit_is_copied_to_the_other_clips_of_its_pattern() {
    let (state, pattern) = song();
    let clips: Clips = [("a", &[][..]), ("b", &[][..])]
        .map(|(id, events)| (id.to_owned(), clip(events)))
        .into();
    let copied = state.copy_clips(&[(pattern, "a".to_owned())], &clips, 48000.0);
    let ids: Vec<_> = copied.iter().map(|c| c["clipId"].clone()).collect();
    assert_eq!(ids, [json!("b")]);
}

#[test]
fn an_audition_clip_gone_from_the_timeline_ends_the_audition() {
    let mut state = State::default();
    let pattern = state.collection.create_pattern("t");
    state.auditioned(pattern, "a".into());
    let clips: Clips = [("a".to_owned(), clip(&first_note()))].into();
    state.write_back_audition(&clips);
    assert_eq!(state.audition.as_ref().map(|a| a.pattern), Some(pattern));
    state.collection.set_events(pattern, Vec::new()).unwrap();
    // The same clip read again is not taken back.
    state.write_back_audition(&clips);
    assert_eq!(events(&state, pattern), []);
    state.write_back_audition(&Clips::new());
    assert!(state.audition.is_none());
}

#[test]
fn a_restored_projects_clips_go_with_the_first_audition_or_song() {
    let restored = |state: &mut State| state.exported = vec!["x".into()];
    let (mut state, pattern) = song();
    state.song = None;
    restored(&mut state);
    let args = state.audition_args(pattern).unwrap();
    assert_eq!(args["remove"], json!(["x"]));
    state.auditioned(pattern, "a".into());
    assert!(state.exported.is_empty());

    restored(&mut state);
    let rendered = state.collection.render();
    let args = state.song_args(&rendered, None, 120.0, 48000.0);
    assert_eq!(args["remove"], json!(["a", "x"]));
    state.wrote_song(vec!["b".into(), "c".into()], &rendered, 120.0, None);
    assert!(state.exported.is_empty());
}

#[test]
fn a_scene_takes_the_songs_place_and_loops_whole_past_the_repeat() {
    let (mut state, pattern) = song();
    state.repeat = Some((2, 2));
    let cell = crate::SceneCell {
        id: 0,
        lane: 0,
        measure: 1,
        pattern,
        disabled: false,
    };
    let scene = state.collection.add_scene("A", 2, [cell]).unwrap();
    let rendered = state.collection.render_scene(scene);
    let args = (state.scene_args(scene, &rendered, Some(0), 120.0, 48000.0)).unwrap();
    // 120 BPM at 48 kHz: a measure is 96000 samples.
    assert_eq!(args["loop"], json!([0, 192000]));
    assert_eq!(args["play"], json!(0.0));
    assert_eq!(args["remove"], json!(["a", "b"]));
    assert_eq!(args["clips"][0]["positionSamples"], json!(96000));
    assert_eq!(state.sounding(), Sounding::Song);
    state.wrote_song(vec!["c".into()], &rendered, 120.0, Some(scene));
    assert_eq!(state.sounding(), Sounding::Scene(scene));
    assert_eq!(state.written_loop(), Some((0, 2 * MEASURE_TICKS)));
    assert!(state
        .scene_args(scene + 9, &[], None, 120.0, 48000.0)
        .is_none());
}
