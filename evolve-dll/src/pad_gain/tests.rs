use super::*;
use crate::level::CEILING;

const RATE: f64 = 48_000.0;
const FRAMES: usize = 480;
const TARGET: f64 = 0.251188643150958; // -12 dBFS
const ON: [u32; 2] = [0x4090_3c00, 0x8000_0000];
const OFF: [u32; 2] = [0x4080_3c00, 0];
const MIDI1_ON: u32 = 0x2091_3d40;
const MIDI1_OFF: u32 = 0x2091_3d00;
const CHORD_ON: [u32; 3] = [ON[0], ON[1], MIDI1_ON];
const CHORD_OFF: [u32; 3] = [OFF[0], OFF[1], MIDI1_OFF];

fn render(id: i32, raw: f64, events: &[u32]) -> (f64, f64) {
    let mut left = [raw; FRAMES];
    let mut right = [-raw * 0.5; FRAMES];
    let out = [left.as_mut_ptr().cast(), right.as_mut_ptr().cast()];
    unsafe {
        repl_pad_gain_process(
            id,
            out.as_ptr(),
            out.len(),
            FRAMES,
            RATE,
            true,
            events.as_ptr(),
            events.len(),
        )
    };
    (left[FRAMES - 1], right[FRAMES - 1])
}

fn hold(id: i32, raw: f64, events: &[u32]) -> (f64, f64) {
    render(id, raw, events);
    for _ in 0..30 {
        render(id, raw, &[]);
    }
    render(id, raw, &[])
}

/// The slots and the limiter are the process's own.
static SERIAL: Mutex<()> = Mutex::new(());

#[test]
fn a_browsed_patch_is_raised_or_lowered_and_keeps_its_balance_beside_the_pads() {
    let _serial = SERIAL.lock().unwrap();
    const LOUD: i32 = 41;
    const QUIET: i32 = 42;
    const PAD: i32 = 43;
    let browsed = |ids: &[i32]| assert!(unsafe { repl_patch_gain_set(ids.as_ptr(), ids.len()) });
    let pads = |ids: &[i32]| assert!(unsafe { repl_pad_gain_set(ids.as_ptr(), ids.len()) });
    browsed(&[LOUD, QUIET]);
    // The first loud block is lowered before it reaches the mix.
    assert!(render(LOUD, 1.0, &ON).0 < TARGET + 0.001);
    assert!((hold(LOUD, 1.0, &[]).0 - TARGET).abs() < 0.001);
    assert!((hold(QUIET, 0.05, &ON).0 - TARGET).abs() < 0.003);
    // A softer note stays softer.
    render(LOUD, 0.25, &OFF);
    assert!((hold(LOUD, 0.25, &ON).0 - TARGET / 4.0).abs() < 0.001);

    // Neither list ends the other, and the limiter lasts as long as either.
    pads(&[PAD]);
    pads(&[]);
    assert!((render(QUIET, 0.05, &[]).0 - TARGET).abs() < 0.003);
    assert!((render(MASTER, 1.8, &[]).0 - CEILING).abs() < 1e-12);
    browsed(&[]);
    assert_eq!(render(QUIET, 0.05, &[]).0, 0.05);
    assert_eq!(render(MASTER, 1.8, &[]).0, 1.8);
}

#[test]
fn boosts_the_first_chord_and_readapts_to_a_single_note_per_instance() {
    let _serial = SERIAL.lock().unwrap();
    const QUIET: i32 = 3;
    const LOUD: i32 = 7;
    const OTHER: i32 = 10;
    let configure = |ids: &[i32]| assert!(unsafe { repl_pad_gain_set(ids.as_ptr(), ids.len()) });
    configure(&[QUIET, LOUD]);
    assert!(repl_pad_gain_read(QUIET).is_nan());
    let chord = hold(QUIET, 0.12, &CHORD_ON).0;
    assert!((chord - 0.251).abs() < 0.003, "{chord}");
    let chord_gain = repl_pad_gain_read(QUIET);
    let released = render(QUIET, 0.07, &CHORD_OFF).0;
    assert!((released - 0.07 * f64::from(chord_gain)).abs() < 1e-7);
    assert_eq!(repl_pad_gain_read(QUIET), chord_gain);
    assert_eq!(hold(LOUD, 0.40, &ON).0, 0.40);

    let (boosted, right) = hold(QUIET, 0.05, &ON);
    assert!((boosted - 0.251).abs() < 0.003, "{boosted}");
    assert!((f64::from(repl_pad_gain_read(QUIET)) - boosted / 0.05).abs() < 1e-6);
    assert_eq!(repl_pad_gain_read(LOUD), 1.0);
    assert_eq!(right, -boosted * 0.5);
    assert!(repl_pad_gain_read(QUIET) > 2.0 * chord_gain);
    assert_eq!(render(QUIET, 0.60, &[MIDI1_ON]).0, 0.60);
    assert_eq!(repl_pad_gain_read(QUIET), 1.0);
    assert_eq!(render(LOUD, 0.40, &[]).0, 0.40);
    assert_eq!(render(OTHER, 0.01, &ON).0, 0.01);

    let (left, right) = render(MASTER, 1.8, &[]);
    assert!((left - CEILING).abs() < 1e-12);
    assert_eq!(right, -left * 0.5);
    assert!((f64::from(repl_pad_gain_read(MASTER)) - left / 1.8).abs() < 1e-7);
    render(MASTER, 0.0, &[]);
    assert!(repl_pad_gain_read(MASTER) > (left / 1.8) as f32);

    configure(&[]);
    assert!(repl_pad_gain_read(QUIET).is_nan());
    assert!(repl_pad_gain_read(MASTER).is_nan());
    assert_eq!(render(MASTER, 1.8, &[]).0, 1.8);
    assert_eq!(render(QUIET, 0.05, &[]).0, 0.05);
    configure(&[QUIET]);
    assert!(repl_pad_gain_read(QUIET).is_nan());
    assert_eq!(render(QUIET, 0.05, &[]).0, 0.05);
    assert_eq!(repl_pad_gain_read(QUIET), 1.0);

    // Others joining and leaving around a playing instance leave its gain and the limiter's.
    hold(QUIET, 0.05, &ON);
    let gain = repl_pad_gain_read(QUIET);
    assert!(gain > 4.0, "{gain}");
    render(MASTER, 1.8, &[]);
    render(MASTER, 0.0, &[]);
    let limited = repl_pad_gain_read(MASTER);
    assert!(limited < 1.0, "{limited}");
    let joined: Vec<i32> = (20..35).chain([QUIET]).collect();
    for ids in [&[LOUD, QUIET][..], &joined, &[QUIET]] {
        let before = repl_pad_gain_read(QUIET);
        configure(ids);
        assert_eq!(repl_pad_gain_read(QUIET), before);
        assert_eq!(repl_pad_gain_read(MASTER), limited);
        let held = render(QUIET, 0.05, &[]).0;
        assert!((held - 0.05 * f64::from(gain)).abs() < 0.001, "{held}");
    }
    // One that left and came back starts over.
    assert!(repl_pad_gain_read(LOUD).is_nan());
    configure(&[LOUD]);
    configure(&[LOUD, QUIET]);
    assert!(repl_pad_gain_read(QUIET).is_nan());
    assert_eq!(render(QUIET, 0.05, &[]).0, 0.05);
    configure(&[]);
}

#[test]
fn release_stops_an_unfinished_gain_increase_and_can_reduce_it() {
    let mut measurement = Measurement::new(RATE, Reference::Onset);
    measurement.events(&ON);
    assert_eq!(measurement.observe(0.025, FRAMES * 4, 1.0), 1.0);
    assert!(measurement.observe(0.025, FRAMES * 4, 1.0) > 2.0);
    measurement.events(&OFF);
    assert_eq!(measurement.observe(0.02, FRAMES, 2.0), 2.0);
    assert_eq!(measurement.observe(0.001, FRAMES * 100, 2.0), 2.0);
    assert_eq!(measurement.observe(0.4, FRAMES, 2.0), 1.0);
    assert_eq!(measurement.observe(0.001, FRAMES * 100, 1.0), 1.0);
}

#[test]
fn held_chord_keeps_its_peak_until_the_next_note_on() {
    let mut measurement = Measurement::new(RATE, Reference::Onset);
    measurement.events(&CHORD_ON);
    assert_eq!(measurement.observe(0.10, FRAMES * 3, 1.0), 1.0);
    assert_eq!(measurement.observe(0.12, FRAMES, 1.0), 1.0);
    let chord_gain = measurement.observe(0.12, FRAMES * 4, 1.0);
    assert!((chord_gain * 0.12 - TARGET).abs() < 1e-12);
    assert_eq!(
        measurement.observe(0.015, FRAMES * 100, chord_gain),
        chord_gain
    );
    measurement.events(&OFF); // One chord note is still held.
    assert_eq!(
        measurement.observe(0.012, FRAMES * 100, chord_gain),
        chord_gain
    );

    measurement.events(&[MIDI1_ON]);
    assert_eq!(
        measurement.observe(0.04, FRAMES * 3, chord_gain),
        chord_gain
    );
    let single_gain = measurement.observe(0.04, FRAMES * 3, chord_gain);
    assert!(single_gain > 2.0 * chord_gain);
    measurement.events(&[MIDI1_OFF]);
    assert_eq!(
        measurement.observe(0.01, FRAMES * 100, single_gain),
        single_gain
    );
}

#[test]
fn noise_and_silence_do_not_raise_gain_after_a_note_on() {
    let mut measurement = Measurement::new(RATE, Reference::Onset);
    assert_eq!(measurement.observe(0.05, FRAMES * 12, 1.0), 1.0);
    assert_eq!(measurement.observe(0.0005, FRAMES, 1.0), 1.0);
    measurement.events(&ON);
    assert_eq!(measurement.observe(0.0005, FRAMES * 12, 1.0), 1.0);
    assert_eq!(measurement.observe(0.00001, FRAMES * 12, 1.0), 1.0);
    assert_eq!(measurement.observe(0.006, FRAMES, 1.0), 1.0);
    assert!((db(measurement.observe(0.006, FRAMES * 30, 1.0)) - 18.0).abs() < 1e-10);
}

#[test]
fn a_single_note_recovers_under_a_chord_tail_but_a_repeat_does_not_follow_its_decay() {
    let settle = |first: &[u32], off: &[u32]| {
        let mut measurement = Measurement::new(RATE, Reference::Onset);
        measurement.events(first);
        let mut gain = measurement.observe(0.12, FRAMES * 10, 1.0);
        measurement.events(off);
        measurement.events(&ON);
        for _ in 0..30 {
            gain = measurement.observe(0.10, FRAMES, gain);
        }
        for _ in 0..70 {
            gain = measurement.observe(0.05, FRAMES, gain);
        }
        // The re-measurement ends; a later fade is not followed.
        measurement.observe(0.05, FRAMES * 200, gain);
        for _ in 0..100 {
            gain = measurement.observe(0.02, FRAMES, gain);
        }
        gain
    };
    let after_chord = settle(&CHORD_ON, &CHORD_OFF);
    assert!((after_chord * 0.05 - 0.251).abs() < 0.001, "{after_chord}");
    let repeat = settle(&ON, &OFF);
    assert!((repeat * 0.10 - 0.251).abs() < 0.001, "{repeat}");
}

/// The gain at an attack, as the gain each block ends with.
struct Attack {
    onset: f64,
    during: Vec<f64>,
}

impl Attack {
    /// How far the gain rose above the onset while the sound was still growing.
    fn rise_db(&self) -> f64 {
        db(self.during.iter().copied().fold(self.onset, f64::max) / self.onset)
    }

    /// The widest change of the output to input ratio within the attack.
    fn spread_db(&self) -> f64 {
        let highest = self.during.iter().copied().fold(self.onset, f64::max);
        let lowest = self.during.iter().copied().fold(self.onset, f64::min);
        db(highest / lowest)
    }
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// Plays `level`, a peak over the seconds since `events`, and returns each block's gain.
fn play(
    instance: &mut Instance,
    frames: usize,
    seconds: f64,
    events: &[u32],
    level: impl Fn(f64) -> f64,
) -> Vec<f64> {
    (0..(seconds * RATE / frames as f64).ceil() as usize)
        .map(|block| {
            let mut samples: Vec<f64> = (0..frames)
                .map(|i| level((block * frames + i) as f64 / RATE))
                .collect();
            let events = if block == 0 { events } else { &[] };
            instance.process(&mut [&mut samples], frames, events);
            instance.gain
        })
        .collect()
}

/// Four notes that grow in a straight line to `peak` over `seconds`, stay there
/// for one second, and release within 0.1 s of a 0.3 s rest.
fn slow_attacks(seconds: f64, peak: f64, frames: usize) -> Vec<Attack> {
    let mut instance = Instance::new(1, RATE, Reference::Onset);
    (0..4)
        .map(|_| {
            let onset = instance.gain;
            let during = play(&mut instance, frames, seconds, &ON, |t| {
                peak * (t / seconds).min(1.0)
            });
            play(&mut instance, frames, 1.0, &[], |_| peak);
            play(&mut instance, frames, 0.3, &OFF, |t| {
                peak * (1.0 - t / 0.1).max(0.0)
            });
            Attack { onset, during }
        })
        .collect()
}

#[test]
fn gain_does_not_rise_while_a_slow_attack_grows() {
    let mut failures = Vec::new();
    for (seconds, frames) in [0.3, 1.0, 3.0, 5.0]
        .into_iter()
        .flat_map(|seconds| [(seconds, 480), (seconds, 1024)])
    {
        for (index, attack) in slow_attacks(seconds, 0.1, frames).iter().enumerate() {
            let (onset, rise, spread) = (db(attack.onset), attack.rise_db(), attack.spread_db());
            // The first note is raised once it has grown, so the later ones start there.
            let expected = if index == 0 { 0.0 } else { 8.0 };
            if (onset - expected).abs() > 0.1 || rise > 0.01 || (index > 0 && spread > 1.0) {
                failures.push((seconds, frames, index + 1, onset, rise, spread));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "(attack s, frames, note, onset dB, rise dB, spread dB): {failures:?}"
    );
}

#[test]
fn short_repeated_notes_are_raised() {
    for frames in [480, 1024] {
        let mut instance = Instance::new(1, RATE, Reference::Onset);
        for _ in 0..16 {
            play(&mut instance, frames, 0.08, &ON, |t| {
                0.05 * (-5.0 * t).exp()
            });
            play(&mut instance, frames, 0.04, &OFF, |_| 0.0);
        }
        let output = 0.05 * instance.gain;
        assert!((output - TARGET).abs() < 0.01, "{frames} frames: {output}");
    }
}

#[test]
fn a_decaying_note_under_a_chord_tail_keeps_the_gain_of_the_chord() {
    let mut instance = Instance::new(1, RATE, Reference::Onset);
    play(&mut instance, FRAMES, 1.0, &CHORD_ON, |_| 0.2);
    play(&mut instance, FRAMES, 0.02, &CHORD_OFF, |_| 0.2);
    let chord = instance.gain;
    let gains = play(&mut instance, FRAMES, 4.0, &ON, |t| {
        0.2 * (1.0 - t / 0.5).max(0.0) + 0.1 * (-t).exp()
    });
    let raised = db(gains.iter().copied().fold(0.0, f64::max) / chord);
    assert!(raised < 0.1, "{raised} dB");
}

#[test]
fn a_slow_attack_hidden_under_a_chord_tail_is_not_raised_past_its_own_level() {
    for (release, seconds, frames) in [0.2, 0.5, 1.0]
        .into_iter()
        .flat_map(|release| [1.0, 3.0].map(|seconds| (release, seconds)))
        .flat_map(|(release, seconds)| [480, 1024].map(|frames| (release, seconds, frames)))
    {
        let mut instance = Instance::new(1, RATE, Reference::Onset);
        play(&mut instance, frames, 1.0, &CHORD_ON, |_| 0.2);
        play(&mut instance, frames, 0.02, &CHORD_OFF, |_| 0.2);
        let gains = play(&mut instance, frames, 5.0, &ON, |t| {
            0.2 * (1.0 - t / release).max(0.0) + 0.1 * (t / seconds).min(1.0)
        });
        let own = TARGET / 0.1;
        let highest = db(gains.iter().copied().fold(0.0, f64::max) / own);
        let last = db(instance.gain / own);
        assert!(
            highest < 1.0 && last > -1.0,
            "release {release} s, attack {seconds} s: highest {highest} dB, last {last} dB"
        );
    }
}
