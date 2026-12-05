use super::*;

const BAR: u64 = MEASURE_TICKS;

fn on1(pitch: u32) -> Vec<u32> {
    vec![0x2090_0064 | pitch << 8]
}

fn off1(pitch: u32) -> Vec<u32> {
    vec![0x2080_0000 | pitch << 8]
}

fn on2(pitch: u32) -> Vec<u32> {
    vec![0x4090_0000 | pitch << 8, 0xc800_0000]
}

fn off2(pitch: u32) -> Vec<u32> {
    vec![0x4080_0000 | pitch << 8, 0]
}

fn ev(tick: u64, words: Vec<u32>) -> Event {
    Event { tick, words }
}

/// Two patterns of one measure on two tracks, and two lanes.
fn song() -> (Collection, [u64; 2], [u64; 2]) {
    let mut c = Collection::default();
    let a = c.create_pattern("track_0");
    let b = c.create_pattern("track_1");
    let lanes = [c.add_lane(), c.add_lane()];
    (c, [a, b], lanes)
}

#[test]
fn a_created_pattern_is_one_empty_four_four_measure() {
    let mut c = Collection::default();
    let id = c.create_pattern("track_3");
    let p = c.pattern(id).unwrap();
    assert_eq!(p.container, "track_3");
    assert_eq!(p.meters, vec![Meter::FOUR_FOUR]);
    assert_eq!(p.length(), 1920);
    assert!(p.events.is_empty());
}

#[test]
fn ids_are_unique_across_records() {
    let (mut c, [a, b], [l1, l2]) = song();
    let placement = c.place(l1, 1, a).unwrap();
    let mut ids = vec![a, b, l1, l2, placement];
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5);
}

#[test]
fn a_placement_on_the_last_lane_adds_an_empty_lane_below() {
    let (mut c, [a, b], [first, last]) = song();
    c.place(first, 1, a).unwrap();
    assert_eq!(c.lanes.len(), 2);
    let placement = c.place(last, 1, a).unwrap();
    assert_eq!(c.lanes.len(), 3);
    let new_last = c.lanes[2].id;
    c.move_placement(placement, new_last, 3).unwrap();
    assert_eq!(c.lanes.len(), 4);
    let names: Vec<_> = c.lanes.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "3", "4"]);
    // A rejected drop adds nothing.
    assert_eq!(c.place(new_last, 3, b), Err(Error::Overlap));
    assert_eq!(c.lanes.len(), 4);
}

#[test]
fn overlapping_placements_on_one_lane_are_rejected() {
    let (mut c, [a, b], [lane, _]) = song();
    c.place(lane, 2, a).unwrap();
    assert_eq!(c.place(lane, 2, b), Err(Error::Overlap));
    assert_eq!(c.placements.len(), 1);
    c.place(lane, 1, b).unwrap();
    c.place(lane, 3, b).unwrap();
}

#[test]
fn a_longer_pattern_covers_its_following_measures() {
    let (mut c, [a, b], [lane, _]) = song();
    c.patterns[0].meters.push(Meter::FOUR_FOUR);
    c.place(lane, 1, a).unwrap();
    assert_eq!(c.place(lane, 2, b), Err(Error::Overlap));
    c.place(lane, 3, b).unwrap();
}

#[test]
fn a_moved_placement_may_overlap_where_it_was_but_not_another() {
    let (mut c, [a, b], [l1, l2]) = song();
    c.patterns[0].meters.push(Meter::FOUR_FOUR);
    let long = c.place(l1, 1, a).unwrap();
    c.place(l1, 5, b).unwrap();
    assert_eq!(c.move_placement(long, l1, 2), Ok(true));
    assert_eq!((c.placements[0].lane, c.placements[0].measure), (l1, 2));
    assert_eq!(c.move_placement(long, l1, 4), Err(Error::Overlap));
    assert_eq!(c.placements[0].measure, 2);
    assert_eq!(c.move_placement(long, l2, 5), Ok(true));
    assert_eq!(c.move_placement(long, l2, 5), Ok(false));
    assert_eq!((c.placements[0].lane, c.placements[0].measure), (l2, 5));
    assert_eq!(c.move_placement(long, l2, 0), Err(Error::InvalidMeasure));
}

#[test]
fn a_deleted_pattern_takes_its_placements_with_it() {
    let (mut c, [a, b], [l1, l2]) = song();
    c.place(l1, 1, a).unwrap();
    c.place(l2, 3, a).unwrap();
    let kept = c.place(l1, 2, b).unwrap();
    c.delete_pattern(a).unwrap();
    assert!(c.pattern(a).is_none());
    assert_eq!(
        c.placements.iter().map(|p| p.id).collect::<Vec<_>>(),
        [kept]
    );
    assert_eq!(c.delete_pattern(a), Err(Error::UnknownPattern));
}

#[test]
fn the_same_measure_on_different_lanes_is_allowed() {
    let (mut c, [a, _], [l1, l2]) = song();
    c.place(l1, 1, a).unwrap();
    c.place(l2, 1, a).unwrap();
    assert_eq!(c.render().len(), 2);
}

#[test]
fn placing_checks_lane_pattern_and_measure() {
    let (mut c, [a, _], [lane, _]) = song();
    assert_eq!(c.place(999, 1, a), Err(Error::UnknownLane));
    assert_eq!(c.place(lane, 1, 999), Err(Error::UnknownPattern));
    assert_eq!(c.place(lane, 0, a), Err(Error::InvalidMeasure));
}

#[test]
fn removing_a_placement_frees_its_measures() {
    let (mut c, [a, b], [lane, _]) = song();
    let placement = c.place(lane, 1, a).unwrap();
    c.remove(placement).unwrap();
    assert_eq!(c.remove(placement), Err(Error::UnknownPlacement));
    c.place(lane, 1, b).unwrap();
}

#[test]
fn a_commented_out_placement_is_not_rendered_until_commented_back_in() {
    let (mut c, [a, b], [l1, l2]) = song();
    let kept = c.place(l1, 1, a).unwrap();
    let out = c.place(l2, 1, b).unwrap();
    c.toggle_comment(out).unwrap();
    assert!(c.placements.iter().any(|p| p.id == out && p.disabled));
    let rendered = |c: &Collection| c.render().iter().map(|r| r.placement).collect::<Vec<_>>();
    assert_eq!(rendered(&c), [kept]);
    c.toggle_comment(out).unwrap();
    assert_eq!(rendered(&c), [kept, out]);
    assert_eq!(c.toggle_comment(999), Err(Error::UnknownPlacement));
}

#[test]
fn a_commented_out_placement_still_occupies_its_measures() {
    let (mut c, [a, b], [lane, _]) = song();
    let placement = c.place(lane, 1, a).unwrap();
    c.toggle_comment(placement).unwrap();
    assert_eq!(c.place(lane, 1, b), Err(Error::Overlap));
    let other = c.place(lane, 2, b).unwrap();
    assert_eq!(c.move_placement(other, lane, 1), Err(Error::Overlap));
}

#[test]
fn render_puts_each_placement_at_its_measure_with_the_pattern_events() {
    let (mut c, [a, b], [l1, l2]) = song();
    let notes = vec![ev(0, on2(60)), ev(120, off2(60))];
    c.set_events(a, notes.clone()).unwrap();
    let pa = c.place(l1, 3, a).unwrap();
    let pb = c.place(l2, 1, b).unwrap();
    assert_eq!(
        c.render(),
        vec![
            Rendered {
                placement: pa,
                pattern: a,
                track_id: "track_0".into(),
                start_tick: 2 * BAR,
                length_ticks: BAR,
                events: notes,
            },
            Rendered {
                placement: pb,
                pattern: b,
                track_id: "track_1".into(),
                start_tick: 0,
                length_ticks: BAR,
                events: vec![],
            },
        ]
    );
}

#[test]
fn set_events_reports_whether_anything_changed() {
    let (mut c, [a, _], _) = song();
    let notes = vec![ev(0, on1(60)), ev(480, off1(60))];
    assert_eq!(c.set_events(a, notes.clone()), Ok(true));
    assert_eq!(c.set_events(a, notes), Ok(false));
    assert_eq!(c.set_events(999, vec![]), Err(Error::UnknownPattern));
}

#[test]
fn from_clip_drops_the_noop_marker() {
    let clip = vec![ev(0, on2(60)), ev(120, off2(60)), ev(BAR, vec![0])];
    assert_eq!(
        from_clip(&clip, BAR),
        vec![ev(0, on2(60)), ev(120, off2(60))]
    );
    assert_eq!(from_clip(&[ev(BAR, vec![0])], BAR), vec![]);
}

#[test]
fn from_clip_cuts_notes_at_the_pattern_length() {
    // MIDI 1.0 and 2.0 alike: a note past the end is dropped with its Note Off, a note
    // crossing the end ends there, and a note with no Note Off gets one at the end.
    for (on, off) in [
        (on1 as fn(u32) -> Vec<u32>, off1 as fn(u32) -> Vec<u32>),
        (on2, off2),
    ] {
        let clip = vec![
            ev(0, on(60)),
            ev(1800, on(62)),
            ev(1900, on(64)),
            ev(1920, off(60)),
            ev(1920, on(65)),
            ev(2000, off(62)),
            ev(2040, off(65)),
        ];
        assert_eq!(
            from_clip(&clip, BAR),
            vec![
                ev(0, on(60)),
                ev(1800, on(62)),
                ev(1900, on(64)),
                ev(1920, off(60)),
                ev(1920, off(62)),
                ev(1920, off(64)),
            ]
        );
    }
}

#[test]
fn from_clip_treats_a_velocity_zero_note_on_as_note_off() {
    let clip = vec![ev(0, on1(60)), ev(2400, vec![0x2090_3c00])];
    assert_eq!(
        from_clip(&clip, BAR),
        vec![ev(0, on1(60)), ev(1920, vec![0x2090_3c00])]
    );
}

#[test]
fn from_clip_keeps_other_events_inside_the_pattern() {
    let cc = |tick| ev(tick, vec![0x20b0_0740]);
    assert_eq!(from_clip(&[cc(10), cc(BAR)], BAR), vec![cc(10)]);
}

#[test]
fn samples_follow_tempo_and_rate() {
    assert_eq!(samples(480, 120.0, 48_000.0), 24_000);
    assert_eq!(samples(BAR, 120.0, 48_000.0), 96_000);
    assert_eq!(samples(1, 120.0, 44_100.0), 46);
}

#[test]
fn notes_pair_offs_with_the_earliest_held_key_and_last_to_the_end_unended() {
    let events = [
        ev(0, on1(60)),
        ev(0, on2(60)),
        ev(240, off1(60)),
        ev(480, on1(64)),
        ev(960, off2(60)),
    ];
    let note = |pitch, start, end| Note { pitch, start, end };
    assert_eq!(
        notes(&events, BAR),
        [note(60, 0, 240), note(60, 0, 960), note(64, 480, BAR)]
    );
}
