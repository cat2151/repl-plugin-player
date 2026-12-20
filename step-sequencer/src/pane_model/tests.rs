//! Actions on a pane over a context as `repl.stepSequencer` reads it, without UAPMD. The S
//! numbers are the rows of the step sequencer spec table.
use super::{
    action::{self, Action},
    context::Context,
    pane::Pane,
    reply,
};
use serde_json::{json, Value};

const RATE: f64 = 48000.0;
/// One 4/4 measure at 120 BPM.
const BAR: f64 = 96000.0;

/// Track `t1` with one four-measure clip of 480 ticks per beat at 120 BPM from `position`,
/// holding `events`, a NOOP at its end unless `noop` is false.
fn context_with(position: f64, events: Value, playing: Option<f64>, tempos: Value) -> Context {
    let state = json!({"tempo":120.0, "isPlaying":playing.is_some(),
        "playheadSamples":playing.unwrap_or(0.0), "loopEnabled":false});
    Context::read(&json!({
        "trackId":"t1",
        "snapshot":{"state":state, "sampleRate":RATE, "view":{"tempos":tempos, "signatures":[]},
            "tracks":[{"trackIndex":0, "clips":[{"clipId":"c1", "clipType":"midi",
                "positionSamples":position, "durationSamples":4.0 * BAR + 1.0,
                "sourceOffsetSamples":0, "tempo":120.0, "tickResolution":480}]}]},
        "events":{"c1":events}
    }))
    .unwrap()
}

fn context(events: Value) -> Context {
    context_with(0.0, events, None, json!([]))
}

fn on(tick: u64, pitch: u32) -> Value {
    json!({"tick":tick, "words":[0x4090_0000u32 | pitch << 8, 100u32 << 25]})
}

fn off(tick: u64, pitch: u32) -> Value {
    json!({"tick":tick, "words":[0x4080_0000u32 | pitch << 8, 0]})
}

fn noop(tick: u64) -> Value {
    json!({"tick":tick, "words":[0]})
}

fn run(pane: &mut Pane, context: &Context, action: Value) -> Value {
    action::apply(pane, context, Action::parse(&action).unwrap())
}

/// The actions that write the clip or undo a write say so, and only those.
#[test]
fn adr0076_the_actions_that_edit_the_clip() {
    let edits = |action: Value| Action::parse(&action).unwrap().edits();
    let cell = json!({"pitch":60, "step":1});
    for action in [
        json!("toggle"),
        json!("extend"),
        json!("shorten"),
        json!("undo"),
        json!({"click":cell}),
        json!({"draw":[cell]}),
        json!({"resize":{"pitch":60, "step":0, "toStep":2}}),
    ] {
        assert!(edits(action.clone()), "{action}");
    }
    for action in [
        json!("row-next"),
        json!("page-next"),
        json!("filter"),
        json!("loop"),
        json!("play"),
        json!("stop"),
        json!("cancel"),
        json!({"listen":60}),
        json!({"zoom":2.0}),
    ] {
        assert!(!edits(action.clone()), "{action}");
    }
}

#[test]
fn s01_s81_state_shows_the_measure_of_the_clip() {
    let context = context(json!([on(0, 60), off(240, 60), noop(7680)]));
    let mut pane = Pane::default();
    let state = reply::state(&mut pane, &context);
    assert_eq!(state["clipId"], "c1");
    assert_eq!(state["steps"], 16);
    assert_eq!(state["error"], Value::Null);
    // S12: Chord without chords offers the C major pentatonic, and C4 has a note.
    assert_eq!(state["rowSet"], "chord");
    let rows: Vec<u64> = serde_json::from_value(state["rows"].clone()).unwrap();
    let c4 = rows.iter().position(|&p| p == 60).unwrap();
    assert!(!rows.contains(&61) && rows.contains(&62));
    assert_eq!(
        state["cells"][c4][0],
        json!({"kind":"head", "aligned":true})
    );
    assert_eq!(
        state["cells"][c4][1],
        json!({"kind":"continuation", "aligned":true})
    );
    // S42: the cursor starts on the clip's notes, at step 1.
    assert_eq!(state["cursor"], json!({"pitch":60, "step":0}));
}

#[test]
fn listed_rows_take_the_place_of_the_row_set_until_another_track_is_shown() {
    let context = context(json!([
        on(0, 42),
        off(120, 42),
        on(1920, 50),
        off(2040, 50),
        noop(7680)
    ]));
    let mut pane = Pane::default();
    pane.follow("t1");
    let select = |pane: &mut Pane, target: Value| {
        action::select(pane, &context, &target).unwrap();
        reply::state(pane, &context)
    };
    let sets = select(&mut pane, json!({}))["rows"].clone();
    let listed = json!({"notes":[[36, "kick"], [42, "hat"], [44, null]]});
    let state = select(&mut pane, listed.clone());
    // D3 (50) is in the clip's second measure.
    assert_eq!(state["rows"], json!([50, 44, 42, 36]));
    assert_eq!(state["labels"], json!(["D3", "G#2", "42 hat", "36 kick"]));
    assert_eq!(state["tonic"], Value::Null);

    for action in [json!("filter"), json!({"rows":"chromatic"})] {
        run(&mut pane, &context, action);
        let after = reply::state(&mut pane, &context);
        assert_eq!(
            (&after["rows"], &after["rowSet"]),
            (&state["rows"], &json!("chord"))
        );
    }
    // A target without `notes` keeps them.
    assert_eq!(
        select(&mut pane, json!({"measure":2}))["rows"],
        state["rows"]
    );
    assert_eq!(
        select(&mut pane, json!({"notes":null}))["rows"],
        state["rows"]
    );
    let bad = select(&mut pane, json!({"notes":[[128, "x"]]}));
    assert!(
        bad["error"].as_str().unwrap().starts_with("notes: "),
        "{bad}"
    );
    assert_eq!(bad["rows"], state["rows"]);

    assert_eq!(
        select(&mut pane, json!({"measure":1, "notes":[]}))["rows"],
        sets
    );
    select(&mut pane, listed);
    pane.follow("t2");
    assert_eq!(reply::state(&mut pane, &context)["rows"], sets);
}

#[test]
fn s81_a_measure_outside_every_clip_shows_no_grid_and_an_error() {
    // The clip starts at measure 2.
    let context = context_with(BAR, json!([]), None, json!([]));
    let mut pane = Pane::default();
    let state = reply::state(&mut pane, &context);
    assert_eq!(state["clipId"], Value::Null);
    assert_eq!(state["rows"], json!([]));
    assert_eq!(state["error"], "Measure 1 is outside the clip");
    action::select(&mut pane, &context, &json!({"measure":2})).unwrap();
    assert_eq!(reply::state(&mut pane, &context)["error"], Value::Null);
}

#[test]
fn s32_toggle_places_a_note_with_an_audition_and_keeps_a_noop_at_the_end() {
    let context = context(json!([]));
    let mut pane = Pane::default();
    action::select(&mut pane, &context, &json!({"measure":2})).unwrap();
    let effects = run(&mut pane, &context, json!("toggle"));
    let write = &effects["write"];
    assert_eq!(write["clipId"], "c1");
    let ticks: Vec<u64> = write["add"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["tick"].as_u64().unwrap())
        .collect();
    // C4 (the first cursor without notes) on measure 2's first step, then the NOOP at the end.
    assert_eq!(ticks, [1920, 2040, 7680]);
    assert_eq!(write["add"][2]["words"], json!([0]));
    assert_eq!(
        effects["audition"],
        json!({"pitch":60, "group":0, "channel":0})
    );
    assert_eq!(effects["noteOffs"], json!([]));
}

#[test]
fn s32_removing_a_note_has_no_audition_and_an_existing_noop_is_not_added_again() {
    let context = context(json!([on(0, 60), off(120, 60), noop(7680)]));
    let mut pane = Pane::default();
    let effects = run(&mut pane, &context, json!("toggle"));
    assert_eq!(effects["write"]["remove"], json!([1, 0]));
    assert_eq!(effects["write"]["add"], json!([]));
    assert_eq!(effects["audition"], Value::Null);
}

#[test]
fn adr0051_notes_cut_while_sounding_get_a_note_off() {
    // E4 sounds from tick 0 to 960; the playhead is at beat 1 (tick 480).
    let events = json!([on(0, 64), off(960, 64), noop(7680)]);
    let context = context_with(0.0, events, Some(RATE / 2.0), json!([]));
    let mut pane = Pane::default();
    reply::state(&mut pane, &context);
    pane.pitch = Some(64);
    let effects = run(&mut pane, &context, json!("toggle"));
    assert_eq!(
        effects["noteOffs"],
        json!([{"pitch":64, "group":0, "channel":0}])
    );
    // Shrinking the end to tick 360, before the playhead, ends it too.
    let effects = run(
        &mut pane,
        &context,
        json!({"resize":{"pitch":64, "step":0, "toStep":2}}),
    );
    assert_eq!(effects["noteOffs"].as_array().unwrap().len(), 1);
    // A note the playhead has not reached is cut silently.
    let effects = run(
        &mut pane,
        &context,
        json!({"click":{"pitch":64, "step":15}}),
    );
    assert_eq!(effects["noteOffs"], json!([]));
}

#[test]
fn s05_paging_outside_the_clip_stays_without_an_error() {
    let context = context(json!([noop(7680)]));
    let mut pane = Pane::default();
    action::select(&mut pane, &context, &json!({"measure":4})).unwrap();
    run(&mut pane, &context, json!("page-next"));
    assert_eq!((pane.measure, pane.error.as_deref()), (4, None));
    run(&mut pane, &context, json!("page-prev"));
    assert_eq!(
        (pane.measure, pane.a, pane.b, pane.error.as_deref()),
        (3, 3, 3, None)
    );
}

#[test]
fn play_starts_at_the_cursor_without_editing_or_setting_a_loop() {
    let context = context(json!([noop(7680)]));
    let mut pane = Pane::default();
    action::select(&mut pane, &context, &json!({"measure":2})).unwrap();
    run(&mut pane, &context, json!("step-next"));

    let effects = run(&mut pane, &context, json!("play"));
    assert_eq!(effects["play"], json!({"startSeconds":2.125}));
    assert!(effects["write"].is_null() && effects["audition"].is_null());
}

#[test]
fn s35_s36_s37_the_loop_plays_a_to_b_alone_and_a_stays_within_the_clip() {
    let context = context(json!([noop(7680)]));
    let mut pane = Pane::default();
    action::select(&mut pane, &context, &json!({"measure":2})).unwrap();
    run(&mut pane, &context, json!("b-next"));
    assert_eq!((pane.a, pane.b), (2, 3));
    // Without a loop, nothing plays.
    let effects = run(&mut pane, &context, json!("solo"));
    assert!(pane.solo && effects["solo"] == json!([]) && effects["play"].is_null());
    let effects = run(&mut pane, &context, json!("loop"));
    assert_eq!(
        effects["play"],
        json!({"startSamples":96000, "endSamples":288000, "startSeconds":2.0})
    );
    assert_eq!(effects["solo"], json!([{"trackId":"t1", "solo":true}]));
    let effects = run(&mut pane, &context, json!("solo"));
    assert_eq!(effects["solo"], json!([{"trackId":"t1", "solo":false}]));
    // B past the clip is undone with an error.
    run(&mut pane, &context, json!("b-next"));
    let effects = run(&mut pane, &context, json!("b-next"));
    assert_eq!((pane.a, pane.b), (2, 4));
    assert!(pane.error.is_some() && effects["play"].is_null());
    // A never passes B or measure 1.
    for _ in 0..5 {
        run(&mut pane, &context, json!("a-next"));
    }
    assert_eq!(pane.a, 4);
    // Stop ends the loop; the transport loop is the pane's only while it matches.
    let effects = run(&mut pane, &context, json!("stop"));
    assert!(!pane.looping && effects["stop"] == true && effects["clearLoop"] == false);
}

#[test]
fn s34_filter_cycles_and_moves_the_cursor_to_the_nearest_row() {
    let context = context(json!([noop(7680)]));
    let mut pane = Pane::default();
    reply::state(&mut pane, &context);
    pane.pitch = Some(61);
    run(&mut pane, &context, json!({"rows":"chromatic"}));
    assert_eq!(pane.cursor(), 61);
    run(&mut pane, &context, json!("filter"));
    // C# is between C and D in C major; the lower one wins.
    assert_eq!(pane.cursor(), 60);
    assert_eq!(reply::state(&mut pane, &context)["rowSet"], "scale");
}

#[test]
fn a3_harmony_chords_are_placed_by_measure() {
    let context = context(json!([noop(7680)]));
    let mut pane = Pane::default();
    action::select(&mut pane, &context, &json!({"measure":2})).unwrap();
    let harmony = json!({"harmony":{"key":"A", "scale":"minor",
        "chords":[{"measure":1, "chord":"C"}, {"measure":2, "beat":2, "chord":"Am"}]}});
    run(&mut pane, &context, harmony);
    assert_eq!(pane.error, None);
    let state = reply::state(&mut pane, &context);
    let rows: Vec<u8> = serde_json::from_value(state["rows"].clone()).unwrap();
    // C E G, then A C E from step 9: the union is A C E G.
    assert!(rows.iter().all(|p| [0, 4, 7, 9].contains(&(p % 12))));
    assert_eq!(state["tonic"], 9);
    let e4 = rows.iter().position(|&p| p == 64).unwrap();
    let g4 = rows.iter().position(|&p| p == 67).unwrap();
    assert_eq!(state["outside"][g4][7], false);
    assert_eq!(state["outside"][g4][8], true);
    assert_eq!(state["outside"][e4][8], false);
}

#[test]
fn clip_ticks_per_beat_follow_the_master_tempo_map_or_the_clip_tempo() {
    let read = |tempo: f64, tempos: Value| {
        Context::read(&json!({"trackId":"t1", "snapshot":{"state":{"tempo":120.0},
            "sampleRate":RATE, "view":{"tempos":tempos},
            "tracks":[{"clips":[{"clipId":"c1", "clipType":"midi", "positionSamples":0,
                "durationSamples":4.0 * BAR, "tempo":tempo, "tickResolution":480}]}]}}))
        .unwrap()
    };
    // A 60 BPM clip on a 120 BPM timeline plays a tick 480 at one second: beat 2. The clip
    // lasts 16 timeline beats.
    let clip = read(60.0, json!([])).clips[0].grid.clip();
    assert_eq!((clip.ticks_per_beat, clip.end), (240.0, 3840));
    let clip = read(60.0, json!([{"seconds":0.0, "bpm":120.0}])).clips[0]
        .grid
        .clip();
    assert_eq!((clip.ticks_per_beat, clip.end), (480.0, 7680));
}

#[test]
fn adr0051_notes_removed_just_ahead_of_the_playhead_get_a_note_off() {
    // The playhead is at tick 480; UAPMD may have delivered up to 0.1 s (96 ticks) further.
    let events = json!([
        on(520, 64),
        off(600, 64),
        on(720, 67),
        off(840, 67),
        noop(7680)
    ]);
    let context = context_with(0.0, events, Some(RATE / 2.0), json!([]));
    let mut pane = Pane::default();
    reply::state(&mut pane, &context);
    let near = run(&mut pane, &context, json!({"click":{"pitch":64, "step":4}}));
    assert_eq!(
        near["noteOffs"],
        json!([{"pitch":64, "group":0, "channel":0}])
    );
    let far = run(&mut pane, &context, json!({"click":{"pitch":67, "step":6}}));
    assert_eq!(far["noteOffs"], json!([]));
}

#[test]
fn adr0051_the_delivered_span_wraps_to_the_loop_start() {
    // Measure 1 loops; the playhead is 0.05 s before its end, so the head at tick 0 may
    // already have been delivered.
    let events = json!([on(0, 64), off(120, 64), noop(7680)]);
    let mut snapshot = json!({"state":{"tempo":120.0, "isPlaying":true,
        "playheadSamples":BAR - RATE * 0.05, "loopEnabled":true, "loopStartSamples":0,
        "loopEndSamples":BAR},
        "sampleRate":RATE, "view":{"tempos":[]},
        "tracks":[{"clips":[{"clipId":"c1", "clipType":"midi", "positionSamples":0,
            "durationSamples":4.0 * BAR, "tempo":120.0, "tickResolution":480}]}]});
    let read = |snapshot: &Value| {
        Context::read(&json!({"trackId":"t1", "snapshot":snapshot, "events":{"c1":events}}))
            .unwrap()
    };
    let context = read(&snapshot);
    let mut pane = Pane::default();
    reply::state(&mut pane, &context);
    let effects = run(&mut pane, &context, json!({"click":{"pitch":64, "step":0}}));
    assert_eq!(effects["noteOffs"].as_array().unwrap().len(), 1);
    // Without the loop the span runs on into measure 2.
    snapshot["state"]["loopEnabled"] = json!(false);
    let context = read(&snapshot);
    let effects = run(&mut pane, &context, json!({"click":{"pitch":64, "step":0}}));
    assert_eq!(effects["noteOffs"], json!([]));
}

#[test]
fn s30_s31_s06_s20_s39_s40_moves_paging_listen_cancel_and_undo() {
    // 4/4, then 3/4 from measure 2 (beat 4, two seconds).
    let state = json!({"tempo":120.0, "isPlaying":false, "playheadSamples":0.0,
        "loopEnabled":false});
    let signatures = json!([{"seconds":0, "numerator":4, "denominator":4},
        {"seconds":2, "numerator":3, "denominator":4}]);
    let context = Context::read(&json!({"trackId":"t1", "events":{"c1":[noop(7680)]},
        "snapshot":{"state":state, "sampleRate":RATE,
            "view":{"tempos":[], "signatures":signatures},
            "tracks":[{"trackIndex":0, "clips":[{"clipId":"c1", "clipType":"midi",
                "positionSamples":0, "durationSamples":4.0 * BAR + 1.0,
                "sourceOffsetSamples":0, "tempo":120.0, "tickResolution":480}]}]}}))
    .unwrap();
    let mut pane = Pane::default();
    reply::state(&mut pane, &context);
    // S30 on the C major pentatonic rows: up is higher, down lower.
    run(&mut pane, &context, json!("row-prev"));
    assert_eq!(pane.cursor(), 62);
    run(&mut pane, &context, json!("row-next"));
    run(&mut pane, &context, json!("row-next"));
    assert_eq!(pane.cursor(), 57);
    // The steps stop at the measure's ends.
    run(&mut pane, &context, json!("step-prev"));
    assert_eq!(pane.step, 0);
    for _ in 0..20 {
        run(&mut pane, &context, json!("step-next"));
    }
    assert_eq!(pane.step, 15);
    // S31: an octave up from A3 is A4.
    run(&mut pane, &context, json!("octave-up"));
    assert_eq!(pane.cursor(), 69);
    run(&mut pane, &context, json!("octave-down"));
    assert_eq!(pane.cursor(), 57);
    // S06: the 3/4 measure has 12 steps; the cursor keeps within them and A = B = 2.
    run(&mut pane, &context, json!("page-next"));
    assert_eq!((pane.measure, pane.a, pane.b, pane.step), (2, 2, 2, 11));
    assert_eq!(reply::state(&mut pane, &context)["steps"], 12);
    // S20: a label sounds its pitch and takes the cursor, without an edit.
    let effects = run(&mut pane, &context, json!({"listen":64}));
    assert_eq!(effects["audition"]["pitch"], 64);
    assert!(effects["write"].is_null());
    assert_eq!(pane.cursor(), 64);
    // S39, S40.
    assert_eq!(
        run(&mut pane, &context, json!("cancel"))["stopAudition"],
        true
    );
    assert_eq!(run(&mut pane, &context, json!("undo"))["undo"], true);
}
