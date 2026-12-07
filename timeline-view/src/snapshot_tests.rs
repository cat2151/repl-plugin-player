use super::*;

const ON: i64 = 0x4090_3C00;
const OFF: i64 = 0x4080_3C00;

/// One MIDI clip holding C4 for a beat and one audio clip, written as one value.
fn value() -> Value {
    json!({"sampleRate":48000, "state":{"tempo":120, "isPlaying":true, "playheadSamples":24000},
        "evolve":[{"track":0, "gain":0.5, "state":1, "plugin":"P", "patch":null}],
        "tracks":[{"trackIndex":0, "trackId":"t", "nodes":[], "clips":[
            {"clipId":"t::c1", "clipType":"midi", "positionSamples":0, "durationSamples":96000,
                "sourceOffsetSamples":0,
                "midi":{"tickResolution":480, "events":[{"tick":0, "words":[ON, 0x8000_0000_i64]},
                    {"tick":480, "words":[OFF, 0]}]}},
            {"clipId":"t::c2", "clipType":"audio", "filepath":"X:/a.wav", "positionSamples":0,
                "durationSamples":48000, "sourceOffsetSamples":0, "midi":null}]}],
        "view":{"tracks":[{"trackId":"t", "clips":[{"clipId":"t::c1", "events":[
            {"sample":0, "words":[ON, 0x8000_0000_i64]}, {"sample":24000, "words":[OFF, 0]}]}]}],
            "tempos":[], "signatures":[]}})
}

fn notes(view: &View) -> Vec<(u8, f64, f64)> {
    (view.tracks.iter().flat_map(|t| &t.clips))
        .flat_map(|c| &c.notes)
        .map(|n| (n.pitch, n.start, n.end))
        .collect()
}

#[test]
fn midi_clip_ids_are_keyed_like_timeline_midi() {
    let id = |clip: Value| clip_id(&clip);
    assert_eq!(
        id(json!({"clipType":"midi","clipId":"track_1::clip_00000001"})).as_deref(),
        Some("track_1::clip_00000001")
    );
    assert_eq!(
        id(json!({"clipType":"midi","clipId":7})).as_deref(),
        Some("7")
    );
    assert_eq!(
        id(json!({"clipType":"audio","clipId":"track_1::clip_2"})),
        None
    );
}

#[test]
fn split_and_joined_snapshot_is_the_value() {
    let snapshot = Snapshot::from(value());
    assert!(snapshot.light.get("view").is_none());
    assert!(snapshot.light["tracks"][0]["clips"][0]
        .get("midi")
        .is_none());
    assert_eq!(snapshot.to_value(), value());
}

#[test]
fn snapshot_projects_as_the_value_does() {
    let snapshot = Snapshot::from(value());
    let (split, joined) = (snapshot.project(), projection::project(&value()));
    assert_eq!(notes(&split), notes(&joined));
    assert_eq!(notes(&split), [(60, 0.0, 1.0)]);
    let events = |view: &View| view.tracks[0].clips[0].events.len();
    assert_eq!(events(&split), events(&joined));
    let stored = |view: &View| {
        view.tracks[0].clips[0]
            .stored
            .as_ref()
            .map(|s| s.tick_resolution)
    };
    assert_eq!(stored(&split), Some(480));
}

#[test]
fn projection_is_kept_while_only_the_transport_moves() {
    let mut projected = Projected::default();
    let snapshot = Snapshot::from(value());
    let mut view = projected.take(&snapshot, None);
    view.tracks[0].clips[0].label = "kept".into();
    projected.put(view);

    let mut moved = snapshot.clone();
    moved.light["state"]["playheadSamples"] = json!(48000);
    moved.light["state"]["isPlaying"] = json!(false);
    moved.light["evolve"][0]["gain"] = json!(0.25);
    let view = projected.take(&moved, None);
    let fresh = moved.project();
    assert_eq!(view.tracks[0].clips[0].label, "kept");
    assert_eq!(
        (view.playhead, view.tempo, view.playing),
        (fresh.playhead, fresh.tempo, false)
    );
    let gain = |view: &View| view.tracks[0].sounding.as_ref().map(|s| s.gain);
    assert_eq!(gain(&view), Some(0.25));
    projected.put(view);

    let mut tempo = moved.clone();
    tempo.light["state"]["tempo"] = json!(60);
    let view = projected.take(&tempo, None);
    assert_ne!(view.tracks[0].clips[0].label, "kept");
    assert_eq!(notes(&view), [(60, 0.0, 0.5)]);
    projected.put(view);

    let mut edited = value();
    edited["tracks"][0]["clips"][0]["midi"]["events"] = json!([]);
    edited["view"]["tracks"][0]["clips"][0]["events"] = json!([]);
    let mut edited = Snapshot::from(edited);
    edited.light = tempo.light.clone();
    assert!(notes(&projected.take(&edited, None)).is_empty());
}

/// `view` and `midi` as the heavy read gives them, each clip holding `events` as its tag.
fn read(clips: &[(&str, i64)], tempo: i64) -> (Value, Map<String, Value>) {
    let view = json!({"tempos":[{"seconds":0, "bpm":tempo}], "signatures":[],
        "tracks":[{"trackId":"t", "clips":clips.iter()
            .map(|(id, tag)| json!({"clipId":id, "events":[tag]})).collect::<Vec<_>>()}]});
    let midi = clips
        .iter()
        .map(|(id, tag)| (id.to_string(), json!({"events":[tag]})))
        .collect();
    (view, midi)
}

#[test]
fn replaced_reads_only_the_named_clips_again() {
    let (view, midi) = read(&[("a", 1), ("b", 1), ("c", 1)], 120);
    let base = Heavy::read(view, midi);
    let (view, midi) = read(&[("a", 2)], 90);
    let ids = ["a".to_owned(), "c".to_owned()];
    let next = base.replaced(view, midi, &ids, |_| true);
    assert_ne!(next.generation, base.generation);
    assert_eq!(next.clips["a"].events, json!([2]));
    assert_eq!(next.clips["a"].midi, json!({"events":[2]}));
    assert!(Arc::ptr_eq(&next.clips["b"], &base.clips["b"]));
    assert!(
        !next.clips.contains_key("c"),
        "a named clip the read lacks is gone"
    );
    assert_eq!(next.tempo_map["tempos"][0]["bpm"], 90);

    let tempo_map = next.tempo_map.clone();
    let kept = next.replaced(tempo_map, Map::new(), &[], |id| id != "b");
    assert_eq!(kept.clips.keys().collect::<Vec<_>>(), ["a"]);
    assert_eq!(kept.tempo_map["tempos"][0]["bpm"], 90);
}
