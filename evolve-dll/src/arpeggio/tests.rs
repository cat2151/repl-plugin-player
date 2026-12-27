mod song;

use super::{Arpeggio, Note, Phrase, Tempo, Transport};

const RATE: f64 = 48_000.0;
const BLOCKS: [&[u32]; 4] = [&[64], &[480], &[1024], &[1, 333, 64, 1024, 7, 480, 129]];

/// `pitches` one after the other, each `value` ticks long.
fn even(pitches: &[u8], value: u32, bpm: f64) -> Phrase {
    phrase(pitches.iter().map(|pitch| (*pitch, value)), bpm)
}

/// Notes given as (pitch, length), without rests.
fn phrase(notes: impl IntoIterator<Item = (u8, u32)>, bpm: f64) -> Phrase {
    let mut loop_ticks = 0;
    let notes = notes
        .into_iter()
        .map(|(pitch, length)| {
            let tick = loop_ticks;
            loop_ticks += length;
            Note {
                tick,
                length,
                pitch,
                velocity: 100,
            }
        })
        .collect();
    Phrase {
        notes,
        loop_ticks,
        bpm,
        song: Vec::new(),
    }
}

fn song(mut phrase: Phrase, bpm: f64) -> Phrase {
    phrase.song = vec![Tempo {
        seconds: 0.0,
        tick: 0.0,
        bpm,
    }];
    phrase
}

/// Plays a clock in blocks and records what it emits.
struct Player {
    clock: Arpeggio,
    blocks: std::iter::Cycle<std::slice::Iter<'static, u32>>,
    transport: Transport,
    /// Samples rendered so far.
    now: u64,
    /// (sample, pitch, on).
    events: Vec<(u64, u8, bool)>,
}

impl Player {
    fn new(blocks: &'static [u32], phrase: Phrase) -> Self {
        let player = Self {
            clock: Arpeggio::default(),
            blocks: blocks.iter().cycle(),
            transport: Transport {
                playing: true,
                preroll: 0,
                sample: 0,
                loop_range: None,
            },
            now: 0,
            events: Vec::new(),
        };
        player.set(phrase);
        player
    }

    fn set(&self, phrase: Phrase) {
        unsafe { self.clock.set(phrase) }.unwrap();
    }

    fn block(&mut self) {
        let frames = *self.blocks.next().unwrap();
        let mut last = 0;
        unsafe {
            self.clock
                .render(frames, RATE, self.transport, |at, pitch, on, velocity| {
                    assert!(last <= at && at < frames);
                    assert_eq!(velocity, if on { 100 } else { 0 });
                    last = at;
                    self.events.push((self.now + u64::from(at), pitch, on));
                });
        }
        self.now += u64::from(frames);
        if self.transport.playing {
            self.transport.sample += i64::from(frames);
            if let Some((start, end)) = self.transport.loop_range {
                if self.transport.sample >= end {
                    self.transport.sample = start + (self.transport.sample - end) % (end - start);
                }
            }
        }
    }

    fn run_to(&mut self, sample: u64) {
        while self.now < sample {
            self.block();
        }
    }

    fn onsets(&self) -> Vec<(u64, u8)> {
        let ons = self.events.iter().filter(|event| event.2);
        ons.map(|event| (event.0, event.1)).collect()
    }

    /// Exactly one note sounds from the first onset on, and an ending note makes room
    /// before the next one starts.
    fn assert_one_note_sounds(&self) {
        let mut held: Option<u8> = None;
        for (index, &(sample, pitch, on)) in self.events.iter().enumerate() {
            if on {
                assert_eq!(held, None, "two notes at {sample}");
                held = Some(pitch);
            } else {
                assert_eq!(held.take(), Some(pitch), "at {sample}");
                let next = self.events.get(index + 1);
                assert!(
                    next.is_some_and(|next| next.2 && next.0 == sample),
                    "silence from {sample}"
                );
            }
        }
        assert!(held.is_some());
    }
}

fn assert_onsets(actual: &[(u64, u8)], expected: &[(f64, u8)]) {
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (actual.0 as f64 - expected.0).abs() <= 1.0 && actual.1 == expected.1,
            "onset {index}: {actual:?}, not {expected:?}"
        );
    }
    assert_eq!(actual.len(), expected.len());
}

/// Samples per tick.
fn per_tick(bpm: f64) -> f64 {
    60.0 / bpm / 480.0 * RATE
}

#[test]
fn onsets_stay_on_their_samples_for_ten_minutes() {
    let pitches = [60, 64, 67, 72, 67, 64, 62];
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, even(&pitches, 80, 137.0));
        let end = 600 * RATE as u64;
        player.run_to(end);
        let expected: Vec<_> = (0..)
            .map(|i| (i as f64 * 80.0 * per_tick(137.0), pitches[i % 7]))
            .take_while(|(sample, _)| *sample < player.now as f64)
            .collect();
        assert!(expected.len() > 8000);
        assert_onsets(&player.onsets(), &expected);
        player.assert_one_note_sounds();
    }
}

#[test]
fn a_long_phrase_of_uneven_notes_plays_whole() {
    let lengths = [320, 160, 80, 240, 37, 480];
    let notes: Vec<_> = (0..150).map(|i| (i as u8 % 100, lengths[i % 6])).collect();
    for blocks in BLOCKS {
        let phrase = phrase(notes.iter().copied(), 180.0);
        let cycle = phrase.loop_ticks;
        let mut player = Player::new(blocks, phrase.clone());
        player.run_to((f64::from(cycle) * 2.5 * per_tick(180.0)) as u64);
        let expected: Vec<_> = (0..3)
            .flat_map(|n| {
                phrase
                    .notes
                    .iter()
                    .map(move |note| (n * cycle + note.tick, note))
            })
            .map(|(tick, note)| (f64::from(tick) * per_tick(180.0), note.pitch))
            .take_while(|(sample, _)| *sample < player.now as f64)
            .collect();
        assert!(expected.len() > 300);
        assert_onsets(&player.onsets(), &expected);
        player.assert_one_note_sounds();
    }
}

#[test]
fn a_new_phrase_starts_at_its_first_line_and_the_old_note_lasts_until_then() {
    // At 125 BPM a tick is 48 samples.
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, even(&[60], 480, 125.0));
        player.run_to(130 * 48);
        assert!(player.now < 240 * 48);
        player.set(even(&[72, 74], 120, 125.0));
        player.run_to(400 * 48);
        assert_eq!(
            player.events,
            [
                (0, 60, true),
                (240 * 48, 60, false),
                (240 * 48, 72, true),
                (360 * 48, 72, false),
                (360 * 48, 74, true),
            ]
        );
    }
}

#[test]
fn a_repeated_pitch_is_struck_again_after_its_note_off() {
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, even(&[60, 60], 120, 125.0));
        player.run_to(100 * 48);
        player.set(even(&[60], 120, 125.0));
        player.run_to(130 * 48);
        assert_eq!(
            player.events,
            [(0, 60, true), (5760, 60, false), (5760, 60, true)]
        );
    }
}

#[test]
fn value_type_and_key_changes_keep_the_place_in_the_progression() {
    // Two chords of 1920 ticks; the pitches tell which chord sounds.
    let chords = |key: u8, value: u32, down: bool| {
        let count = 1920 / value;
        phrase(
            [40 + key, 80 + key].into_iter().flat_map(move |root| {
                (0..count).map(move |i| {
                    let step = if down { 2 - i % 3 } else { i % 3 };
                    (root + step as u8 * 4, value)
                })
            }),
            125.0,
        )
    };
    let changes = [(0, 80, false), (0, 80, true), (5, 80, true), (5, 480, true)];
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, chords(0, 240, false));
        for (index, (key, value, down)) in changes.into_iter().enumerate() {
            // Once in each half of both chords, off every line.
            player.run_to((index as u64 * 960 + 700) * 48);
            let from = player.now;
            let next = chords(key, value, down);
            player.set(next.clone());
            player.run_to(from + 500 * 48);
            let tick = from.div_ceil(48 * u64::from(value)) * u64::from(value);
            let note = next.notes[(tick as u32 % 3840 / value) as usize];
            let first = player.onsets().into_iter().find(|on| on.0 >= from);
            assert_eq!(first, Some((tick * 48, note.pitch)));
        }
        player.assert_one_note_sounds();
    }
}

#[test]
fn a_new_bpm_goes_on_from_the_current_position() {
    let pitches = [60, 62, 64, 65, 67, 69, 71];
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, even(&pitches, 240, 120.0));
        let mut tick = 0.0;
        let mut expected = Vec::new();
        let mut next = 0;
        for (step, bpm) in [120.0, 61.0, 180.0, 133.7, 90.0].into_iter().enumerate() {
            player.set(even(&pitches, 240, bpm));
            let from = player.now;
            player.run_to(from + 70_001 + step as u64 * 9_973);
            let end = tick + (player.now - from) as f64 / per_tick(bpm);
            while (next * 240) as f64 <= end {
                let at = from as f64 + ((next * 240) as f64 - tick) * per_tick(bpm);
                expected.push((at, pitches[next % 7]));
                next += 1;
            }
            tick = end;
        }
        assert!(expected.len() > 20);
        assert_onsets(&player.onsets(), &expected);
        player.assert_one_note_sounds();
    }
}

#[test]
fn of_many_updates_only_the_last_is_heard() {
    let mut player = Player::new(&[64], even(&[60], 240, 125.0));
    player.run_to(1000);
    for pitch in 0..100 {
        player.set(even(&[pitch], 240, 125.0));
    }
    player.run_to(3 * 240 * 48);
    let heard: Vec<_> = player.onsets().iter().map(|on| on.1).collect();
    assert_eq!(heard, [60, 99, 99]);
}

#[test]
fn one_note_sounds_whatever_the_phrase_changes_to() {
    let mut seed = 1_u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % below
    };
    for blocks in BLOCKS {
        for follows in [false, true] {
            let mut player = Player::new(blocks, even(&[60, 62], 240, 120.0));
            if follows {
                player.set(song(even(&[60, 62], 240, 120.0), 133.0));
                player.transport.loop_range = Some((10_011, 99_998));
            }
            for _ in 0..600 {
                let value = [480, 240, 120, 320, 160, 80][random(6) as usize];
                let count = 1 + random(30);
                let bpm = f64::from(60 + random(121));
                let pitches: Vec<_> = (0..count).map(|_| random(128) as u8).collect();
                let next = even(&pitches, value, bpm);
                player.set(if follows { song(next, 133.0) } else { next });
                let until = player.now + u64::from(random(6000));
                player.run_to(until);
            }
            assert!(player.onsets().len() > 100);
            player.assert_one_note_sounds();
        }
    }
}

#[test]
fn stopping_and_clearing_end_the_note() {
    for following in [false, true] {
        let make = |pitches: &[u8]| {
            let phrase = even(pitches, 240, 125.0);
            if following {
                song(phrase, 125.0)
            } else {
                phrase
            }
        };
        let mut player = Player::new(&[480], make(&[60, 62]));
        player.run_to(4800);
        player.transport.playing = false;
        player.run_to(48_000);
        assert_eq!(player.events, [(0, 60, true), (4800, 60, false)]);

        // Playing on goes on from the same position.
        player.transport.playing = true;
        player.events.clear();
        player.run_to(48_000 + 11_520);
        assert_eq!(player.events, [(48_000 + 11_520 - 4800, 62, true)]);

        let now = player.now;
        player.events.clear();
        unsafe { player.clock.clear() };
        player.run_to(now + 48_000);
        assert_eq!(player.events, [(now, 62, false)]);
    }
}

#[test]
fn a_phrase_set_after_clearing_starts_from_its_beginning() {
    let mut player = Player::new(&[480], even(&[60, 62], 240, 125.0));
    player.run_to(4800);
    // Both arrive in one block.
    unsafe { player.clock.clear() };
    player.set(even(&[72, 74], 240, 125.0));
    player.run_to(9600);
    assert_eq!(
        player.events,
        [(0, 60, true), (4800, 60, false), (4800, 72, true)]
    );
}

#[test]
fn a_rest_ends_the_note_at_its_length() {
    for blocks in BLOCKS {
        let mut resting = even(&[60, 62], 240, 125.0);
        resting.notes[0].length = 100;
        let mut player = Player::new(blocks, resting);
        player.run_to(300 * 48);
        assert_eq!(
            player.events,
            [(0, 60, true), (4800, 60, false), (11_520, 62, true)]
        );
    }
}

#[test]
fn an_invalid_phrase_is_refused_and_the_old_one_goes_on() {
    let valid = || even(&[60, 62], 240, 125.0);
    let mut player = Player::new(&[480], valid());
    let spoil: [fn(&mut Phrase); 10] = [
        |phrase| phrase.notes.clear(),
        |phrase| phrase.loop_ticks = 240,
        |phrase| phrase.notes[1].tick = 0,
        |phrase| phrase.notes[0].length = 0,
        |phrase| phrase.notes[0].pitch = 128,
        |phrase| phrase.notes[0].velocity = 0,
        |phrase| phrase.notes[0].velocity = 128,
        |phrase| phrase.bpm = f64::NAN,
        |phrase| phrase.bpm = 0.0,
        |phrase| {
            let tempo = Tempo {
                seconds: 0.0,
                tick: 0.0,
                bpm: 120.0,
            };
            phrase.song = vec![tempo, tempo];
        },
    ];
    for (index, spoil) in spoil.into_iter().enumerate() {
        let mut phrase = valid();
        spoil(&mut phrase);
        assert!(unsafe { player.clock.set(phrase) }.is_err(), "{index}");
    }
    player.run_to(240 * 48 + 1);
    assert_eq!(player.onsets(), [(0, 60), (11_520, 62)]);
}

#[test]
fn rendering_does_not_touch_the_heap() {
    let clock = Arpeggio::default();
    let transport = Transport {
        playing: true,
        preroll: 0,
        sample: 0,
        loop_range: Some((0, 1000)),
    };
    for following in [false, true] {
        for pitch in 60..70 {
            let phrase = even(&[pitch; 200], 1, 120.0);
            let phrase = if following {
                song(phrase, 120.0)
            } else {
                phrase
            };
            unsafe { clock.set(phrase) }.unwrap();
            let mut events = 0;
            let before = crate::alloc_count::allocations();
            unsafe { clock.render(4096, RATE, transport, |_, _, _, _| events += 1) };
            assert_eq!(crate::alloc_count::allocations(), before);
            assert!(events > 0);
        }
    }
}
