use super::*;
use crate::{first_note, Collection, Meter, MEASURE_TICKS};

const STEP: u64 = MEASURE_TICKS / 16;

fn pattern(measures: usize, events: Vec<Event>) -> Pattern {
    Pattern {
        id: 1,
        container: "track_0".into(),
        name: "Pattern 1".into(),
        meters: vec![Meter::FOUR_FOUR; measures],
        events,
    }
}

fn note(pitch: u32, start: u64, end: u64) -> Vec<Event> {
    vec![
        Event {
            tick: start,
            words: vec![0x4090_0000 | pitch << 8, 0xc800_0000],
        },
        Event {
            tick: end,
            words: vec![0x4080_0000 | pitch << 8, 0],
        },
    ]
}

fn noop(tick: u64) -> seq::Event {
    seq::Event {
        tick,
        words: vec![0],
    }
}

/// The pattern's events as its clip holds them, ended by a NOOP.
fn clip(pattern: &Pattern) -> Vec<seq::Event> {
    let mut clip = events(&pattern.events);
    clip.push(noop(pattern.length()));
    clip
}

/// `(pitch, start, end)` of each note after `action`, and the effects.
fn run(
    pane: &mut Pane,
    pattern: &Pattern,
    clip: &[seq::Event],
    action: Action,
) -> (Vec<(u8, u64, u64)>, Effects) {
    let effects = apply(pane, pattern, clip, action).unwrap();
    let after = effects
        .write
        .as_ref()
        .map_or_else(|| clip.to_vec(), |edit| edit.apply(clip));
    let notes = (seq::notes(&after).into_iter())
        .map(|n| (n.pitch, n.start, n.end))
        .collect();
    (notes, effects)
}

#[test]
fn four_measures_are_sixty_four_steps_and_the_third_starts_at_3840() {
    let sheet = Sheet::new(&pattern(4, Vec::new()));
    assert_eq!(sheet.len(), 64);
    assert_eq!(sheet.bars, [0, 16, 32, 48]);
    assert_eq!(sheet.measure.steps[sheet.bars[2]], 3840);
    assert_eq!(sheet.measure.steps[63], 63 * STEP);
    assert_eq!(sheet.measure.end, 4 * MEASURE_TICKS);
}

#[test]
fn a_three_four_measure_has_twelve_steps() {
    let mut p = pattern(2, Vec::new());
    p.meters[0] = Meter {
        numerator: 3,
        exponent: 2,
        ticks: 3 * 480,
    };
    let sheet = Sheet::new(&p);
    assert_eq!(sheet.bars, [0, 12]);
    assert_eq!(sheet.len(), 28);
    assert_eq!(sheet.measure.steps[12], 3 * 480);
}

#[test]
fn the_cursor_moves_past_a_measure_to_the_last_step() {
    let p = pattern(2, Vec::new());
    let mut pane = Pane::default();
    pane.open(p.id);
    pane.step = 15;
    let right = Action::Move { rows: 0, steps: 1 };
    apply(&mut pane, &p, &clip(&p), right).unwrap();
    assert_eq!(pane.step, 16);
    let far = Action::Move {
        rows: 0,
        steps: 100,
    };
    apply(&mut pane, &p, &clip(&p), far).unwrap();
    assert_eq!(pane.step, 31);
}

#[test]
fn a_click_in_the_second_measure_places_a_note_there() {
    let p = pattern(2, first_note());
    let mut pane = Pane::default();
    pane.open(p.id);
    let click = Action::Click {
        pitch: 64,
        step: 20,
    };
    let (notes, effects) = run(&mut pane, &p, &clip(&p), click);
    assert_eq!(notes, [(60, 0, STEP), (64, 20 * STEP, 21 * STEP)]);
    assert_eq!(effects.listen.map(|l| l.pitch), Some(64));
    assert_eq!((pane.pitch, pane.step), (Some(64), 20));
}

#[test]
fn a_drag_across_a_measure_is_one_note() {
    let p = pattern(2, Vec::new());
    let mut pane = Pane::default();
    pane.open(p.id);
    let draw = Action::Draw(vec![(60, 14), (60, 18)]);
    let (notes, _) = run(&mut pane, &p, &clip(&p), draw);
    assert_eq!(notes, [(60, 14 * STEP, 19 * STEP)]);
}

#[test]
fn an_end_extends_into_the_next_measure() {
    let p = pattern(2, note(60, 15 * STEP, 16 * STEP));
    let mut pane = Pane::default();
    pane.open(p.id);
    pane.shown(&p);
    (pane.pitch, pane.step) = (Some(60), 15);
    let longer = Action::Resize(seq::Length::Longer);
    let (notes, _) = run(&mut pane, &p, &clip(&p), longer);
    assert_eq!(notes, [(60, 15 * STEP, 17 * STEP)]);
    let drag = Action::ResizeTo {
        pitch: 60,
        step: 15,
        to: 20,
    };
    let (notes, _) = run(&mut pane, &p, &clip(&p), drag);
    assert_eq!(notes, [(60, 15 * STEP, 21 * STEP)]);
}

#[test]
fn nothing_goes_past_the_pattern_end() {
    let end = 2 * MEASURE_TICKS;
    let p = pattern(2, note(60, end - STEP, end));
    let mut pane = Pane::default();
    pane.open(p.id);
    pane.shown(&p);
    (pane.pitch, pane.step) = (Some(60), 31);
    let longer = Action::Resize(seq::Length::Longer);
    let (notes, effects) = run(&mut pane, &p, &clip(&p), longer);
    assert_eq!(notes, [(60, end - STEP, end)]);
    assert_eq!(effects.write, None);
    let past = Action::ResizeTo {
        pitch: 60,
        step: 31,
        to: 32,
    };
    assert!(apply(&mut pane, &p, &clip(&p), past).is_err());
    let draw = Action::Draw(vec![(62, 30), (62, 32)]);
    assert!(apply(&mut pane, &p, &clip(&p), draw).is_err());
    let click = Action::Click {
        pitch: 62,
        step: 32,
    };
    assert!(apply(&mut pane, &p, &clip(&p), click).is_err());
}

#[test]
fn an_edit_keeps_the_noop_at_the_end_and_the_other_notes() {
    let mut events = first_note();
    events.extend(note(67, 8 * STEP, 9 * STEP));
    let p = pattern(1, events);
    let clip = clip(&p);
    let mut pane = Pane::default();
    pane.open(p.id);
    for action in [
        Action::Click { pitch: 64, step: 4 },
        Action::Click { pitch: 60, step: 0 },
        Action::Draw(vec![(62, 12), (62, 15)]),
    ] {
        let edit = apply(&mut pane, &p, &clip, action).unwrap().write.unwrap();
        let after = edit.apply(&clip);
        let noops: Vec<_> = after.iter().filter(|e| e.words == [0]).collect();
        assert_eq!(noops, [&noop(MEASURE_TICKS)]);
        assert!(after.iter().all(|e| e.tick <= MEASURE_TICKS));
        let notes = seq::notes(&after);
        assert!(notes.iter().any(|n| (n.pitch, n.start) == (67, 8 * STEP)));
    }
}

#[test]
fn an_edit_of_a_clip_without_a_noop_adds_one() {
    let p = pattern(1, first_note());
    let clip = events(&p.events);
    let mut pane = Pane::default();
    pane.open(p.id);
    let click = Action::Click { pitch: 60, step: 0 };
    let edit = apply(&mut pane, &p, &clip, click).unwrap().write.unwrap();
    assert_eq!(edit.apply(&clip), [noop(MEASURE_TICKS)]);
}

#[test]
fn play_starts_at_the_cursors_tick() {
    let p = pattern(4, Vec::new());
    let mut pane = Pane::default();
    pane.open(p.id);
    pane.step = 33;
    let effects = apply(&mut pane, &p, &clip(&p), Action::Play).unwrap();
    assert_eq!(effects.play, Some(33 * STEP));
    let effects = apply(&mut pane, &p, &clip(&p), Action::Stop).unwrap();
    assert!(effects.stop && effects.stop_listen && effects.write.is_none());
}

#[test]
fn listening_takes_the_first_notes_channel_and_edits_nothing() {
    let mut events = note(60, 0, STEP);
    events[0].words[0] |= 0x0103_0000;
    events[1].words[0] |= 0x0103_0000;
    let p = pattern(1, events);
    let mut pane = Pane::default();
    pane.open(p.id);
    let effects = apply(&mut pane, &p, &clip(&p), Action::Listen(72)).unwrap();
    let expected = Listen {
        pitch: 72,
        group: 1,
        channel: 3,
    };
    assert_eq!(effects.listen, Some(expected));
    assert_eq!(effects.write, None);
    assert!(!Action::Listen(72).edits() && Action::Draw(Vec::new()).edits());
}

#[test]
fn rows_step_through_the_sets_and_zoom_has_a_floor() {
    let p = pattern(1, Vec::new());
    let mut pane = Pane::default();
    pane.open(p.id);
    assert_eq!(pane.set, seq::Set::Chord);
    apply(&mut pane, &p, &[], Action::Rows(None)).unwrap();
    assert_eq!(pane.set, seq::Set::Chromatic);
    let rows = pane.shown(&p).layout.rows;
    assert_eq!(rows.len(), 128);
    apply(&mut pane, &p, &[], Action::Zoom(0.1)).unwrap();
    assert_eq!(pane.zoom, 0.5);
}

#[test]
fn the_first_show_puts_the_cursor_on_the_notes() {
    let p = pattern(1, note(72, 0, STEP));
    let mut pane = Pane::default();
    pane.open(p.id);
    pane.shown(&p);
    assert_eq!(pane.pitch, Some(72));
}

#[test]
fn another_pattern_starts_the_cursor_afresh_and_a_deleted_one_empties_the_pane() {
    let mut c = Collection::default();
    let a = c.create_pattern("track_0");
    let b = c.create_pattern("track_0");
    let mut pane = Pane::default();
    pane.open(a);
    (pane.pitch, pane.step) = (Some(72), 5);
    pane.open(a);
    assert_eq!((pane.pitch, pane.step), (Some(72), 5));
    pane.open(b);
    assert_eq!((pane.pattern, pane.pitch, pane.step), (Some(b), None, 0));
    pane.follow(&c);
    assert_eq!(pane.pattern, Some(b));
    c.delete_pattern(b).unwrap();
    pane.follow(&c);
    assert_eq!(pane.pattern, None);
}

#[test]
fn the_step_sequencer_keys_act_but_those_of_measures_and_loops() {
    assert_eq!(
        Action::key("step-next"),
        Some(Action::Move { rows: 0, steps: 1 })
    );
    assert_eq!(Action::key("undo"), Some(Action::Undo));
    for name in ["page-next", "page-prev", "a-prev", "b-next", "loop", "solo"] {
        assert_eq!(Action::key(name), None, "{name}");
    }
}
