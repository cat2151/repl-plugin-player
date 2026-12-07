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

/// At 120 BPM a beat is half a second; 3/4 starts at 2 s, beat 4.
#[test]
fn signatures_are_given_by_beat() {
    let snapshot = json!({"sampleRate":48000,"state":{"tempo":120},"tracks":[],
        "view":{"tempos":[],"signatures":[
            {"seconds":0,"numerator":4,"denominator":4},
            {"seconds":0,"numerator":4,"denominator":4},
            {"seconds":2,"numerator":3,"denominator":4}],
            "tracks":[]}});
    let view = timeline_view::projection::project(&snapshot);

    let signatures: Vec<_> = signatures(Some(&view))
        .into_iter()
        .map(|s| (s.start, s.numerator, s.denominator))
        .collect();
    assert_eq!(signatures, [(0.0, 4, 4), (4.0, 3, 4)]);
}
