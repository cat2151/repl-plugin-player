use super::{get, repl_arpeggio_api};
use repl_extension_api::arpeggio::{Api, Block, Note, Phrase, Place, TempoPoint};
use std::ffi::{c_void, CStr};

/// A tick is 48 samples at 125 BPM, and 100 samples are a whole number of JR ticks.
const RATE: f64 = 48_000.0;
const BPM: f64 = 125.0;
/// One step, in samples and in JR Timestamp ticks.
const STEP: u32 = 4800;
const STEP_TICKS: u32 = 3125;

fn api() -> &'static Api {
    unsafe { &*repl_arpeggio_api() }
}

struct Host(*mut c_void);

impl Drop for Host {
    fn drop(&mut self) {
        unsafe { (api().destroy)(self.0) };
    }
}

impl Host {
    fn new() -> Self {
        Self(unsafe { (api().create)() })
    }

    /// Plays `pitches` one after the other, one step each.
    fn try_set(&self, track: i32, pitches: &[u8]) -> Result<(), &'static CStr> {
        let notes: Vec<_> = (0..)
            .zip(pitches)
            .map(|(index, &pitch)| Note {
                tick: index * 100,
                length: 100,
                pitch,
                velocity: 100,
            })
            .collect();
        let phrase = Phrase {
            notes: notes.as_ptr(),
            count: notes.len() as u32,
            loop_ticks: notes.len() as u32 * 100,
            bpm: BPM,
        };
        let error = unsafe { (api().set)(self.0, track, &phrase) };
        if error.is_null() {
            Ok(())
        } else {
            Err(unsafe { CStr::from_ptr(error) })
        }
    }

    fn set(&self, track: i32, pitches: &[u8]) {
        self.try_set(track, pitches).unwrap();
    }

    fn clear(&self) {
        unsafe { (api().clear)(self.0) };
    }

    fn changed(&self, index: i32, added: bool) {
        unsafe { (api().tracks_changed)(self.0, index, added) };
    }

    fn set_song(&self, bpm: &[f64]) {
        let points: Vec<_> = bpm
            .iter()
            .map(|&bpm| TempoPoint { seconds: 0.0, bpm })
            .collect();
        unsafe { (api().set_song)(self.0, points.as_ptr(), points.len() as u32) };
    }

    /// The input of `track` after a block of one step, with `clip` already in it.
    fn block(&self, track: i32, group: u8, clip: &[u32]) -> Vec<u32> {
        self.block_at(track, group, clip, 0, (0, 0))
    }

    fn block_at(
        &self,
        track: i32,
        group: u8,
        clip: &[u32],
        sample: i64,
        (loop_start, loop_end): (i64, i64),
    ) -> Vec<u32> {
        let mut words = [0; 64];
        words[..clip.len()].copy_from_slice(clip);
        let mut block = Block {
            track,
            frames: STEP,
            rate: RATE,
            playing: true,
            preroll: 0,
            group,
            sample,
            loop_start,
            loop_end,
            words: words.as_mut_ptr(),
            used: clip.len(),
            capacity: words.len(),
        };
        unsafe { (api().render)(self.0, &mut block) };
        words[..block.used].to_vec()
    }
}

#[test]
fn only_the_set_track_gets_notes_and_the_clip_events_stay() {
    let host = Host::new();
    assert_eq!(unsafe { (api().track)(host.0) }, -1);
    assert_eq!(host.block(0, 0, &[]), []);
    host.set(1, &[60, 62]);
    assert_eq!(unsafe { (api().track)(host.0) }, 1);
    assert_eq!(host.block(0, 0, &[7]), [7]);
    let clip = [0x2090_3064, 0x0020_0000 | (STEP_TICKS - 1), 0x2080_3000];
    let expected = [clip[0], 0x2090_3c64, clip[1], clip[2]];
    assert_eq!(host.block(1, 0, &clip), expected);
    assert_eq!(host.block(1, 0, &[]), [0x2080_3c00, 0x2090_3e64]);
}

#[test]
fn a_note_ends_in_the_group_it_began_in() {
    let host = Host::new();
    host.set(0, &[60, 62]);
    assert_eq!(host.block(0, 0, &[]), [0x2090_3c64]);
    assert_eq!(host.block(0, 3, &[]), [0x2080_3c00, 0x2390_3e64]);
    assert_eq!(host.block(0, 3, &[]), [0x2380_3e00, 0x2390_3c64]);
}

#[test]
fn a_note_ends_on_the_track_it_began_on() {
    for (from, to) in [(0, 2), (2, 0)] {
        let host = Host::new();
        host.set(from, &[60]);
        assert_eq!(host.block(from, 0, &[]), [0x2090_3c64]);
        host.set(to, &[72]);
        // The host renders the tracks in order.
        let blocks = [0, 2, 0, 2].map(|track| (track, host.block(track, 0, &[])));
        let on = |track| {
            let blocks = blocks.iter().filter(|block| block.0 == track);
            blocks
                .flat_map(|block| block.1.iter().copied())
                .collect::<Vec<u32>>()
        };
        assert_eq!(on(from), [0x2080_3c00]);
        assert_eq!(on(to), [0x2090_4864, 0x2080_4800, 0x2090_4864]);
    }
}

#[test]
fn clearing_ends_the_note_once() {
    let host = Host::new();
    host.set(0, &[60]);
    host.block(0, 0, &[]);
    host.clear();
    assert_eq!(host.block(0, 0, &[]), [0x2080_3c00]);
    assert_eq!(host.block(0, 0, &[]), []);
}

#[test]
fn the_notes_follow_their_track_when_others_come_and_go() {
    let host = Host::new();
    host.set(2, &[60, 62]);
    host.block(2, 0, &[]);
    host.changed(3, false);
    host.changed(0, false);
    assert_eq!(host.block(2, 0, &[]), []);
    assert_eq!(host.block(1, 0, &[]), [0x2080_3c00, 0x2090_3e64]);
    host.changed(2, true);
    host.changed(1, true);
    assert_eq!(host.block(1, 0, &[]), []);
    assert_eq!(host.block(2, 0, &[]), [0x2080_3e00, 0x2090_3c64]);
    host.changed(2, false);
    assert_eq!(unsafe { (api().track)(host.0) }, -1);
    assert_eq!([0, 1, 2].map(|track| host.block(track, 0, &[])), [[]; 3]);
}

#[test]
fn a_song_decides_the_place_and_the_speed_while_it_is_there() {
    let host = Host::new();
    let step = i64::from(STEP);
    host.set_song(&[BPM]);
    host.set(0, &[60, 62, 64]);
    let at = |sample, range| host.block_at(0, 0, &[], sample, range);
    assert_eq!(at(step, (0, 0)), [0x2090_3e64]);
    // The loop ends in the middle of the block.
    let half = 0x0020_0000 | ((f64::from(STEP_TICKS) / 2.0).round() as u32);
    assert_eq!(
        at(step * 2, (0, step * 2 + step / 2)),
        [0x2080_3e00, 0x2090_4064, half, 0x2080_4000, 0x2090_3c64]
    );
    // At twice the speed, two steps fit in the block.
    host.set_song(&[BPM * 2.0]);
    assert_eq!(
        at(step, (0, 0)),
        [0x2080_3c00, 0x2090_4064, half, 0x2080_4000, 0x2090_3c64]
    );
    // Without the song the notes go on from tick 400 at their own speed.
    host.set_song(&[]);
    assert_eq!(at(0, (0, 0)), [0x2080_3c00, 0x2090_3e64]);
    assert_eq!(at(0, (0, 0)), [0x2080_3e00, 0x2090_4064]);
    // A song that comes after clearing does not bring the notes back.
    host.clear();
    host.set_song(&[BPM]);
    assert_eq!(at(0, (0, 0)), [0x2080_4000]);
    assert_eq!(at(step, (0, 0)), []);
}

#[test]
fn a_refused_phrase_leaves_the_playing_one() {
    let host = Host::new();
    host.set(0, &[60, 62]);
    host.block(0, 0, &[]);
    for (track, pitches) in [(0, [].as_slice()), (1, &[128]), (-1, &[60])] {
        assert!(host.try_set(track, pitches).is_err());
    }
    assert_eq!(host.block(0, 0, &[]), [0x2080_3c00, 0x2090_3e64]);
}

#[test]
fn rendering_does_not_touch_the_heap() {
    let host = Host::new();
    let mut words = [0; 64];
    for pitch in [60, 62] {
        host.set(0, &[pitch]);
        let mut block = Block {
            track: 0,
            frames: STEP * 3,
            rate: RATE,
            playing: true,
            preroll: 0,
            group: 0,
            sample: 0,
            loop_start: 0,
            loop_end: 0,
            words: words.as_mut_ptr(),
            used: 0,
            capacity: words.len(),
        };
        let before = crate::alloc_count::allocations();
        unsafe { get(host.0).render(&mut block) };
        assert_eq!(crate::alloc_count::allocations(), before);
        assert!(block.used > 0);
    }
}

#[test]
fn the_place_is_where_the_last_block_that_played_ended() {
    let host = Host::new();
    let place = || {
        let mut out = Place::default();
        let found = unsafe { (api().place)(host.0, &mut out) };
        // Ticks to a millionth, as they are sums of fractions.
        found.then(|| (out.sample, (out.tick * 1e6).round() / 1e6))
    };
    assert_eq!(place(), None);
    host.set(0, &[60, 62]);
    host.block(1, 0, &[]);
    assert_eq!(place(), None);
    host.block(0, 0, &[]);
    let step = i64::from(STEP);
    assert_eq!(place(), Some((step, 100.0)));
    host.block_at(0, 0, &[], 50, (0, 0));
    assert_eq!(place(), Some((50 + step, 200.0)));
    // With a song, the tick is the song's at the sample, after the loop's wrap.
    host.set_song(&[BPM]);
    host.block_at(0, 0, &[], step * 2, (0, step * 2 + step / 2));
    assert_eq!(place(), Some((step / 2, 50.0)));
}
