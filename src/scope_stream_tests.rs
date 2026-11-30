use super::*;
use crate::scope::Display;

/// 20 ms at 8 kHz, starting every 67 samples (1/120 s).
const MIX_WIDTH: usize = 160;
const MIX_STEP: u64 = 67;

#[test]
fn master_mix_windows_overlap_at_a_fixed_step_and_reset_on_source_change() {
    assert_eq!(step(8_000, MIX_WIDTH, true) as u64, MIX_STEP);
    let mut stream = Stream::new(8_000, false);
    feed(&mut stream, 1, 69, 0, 10);
    let frames = feed(&mut stream, 2, 129, 10, 320);
    assert_eq!(frames.len(), 3);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.first_sample, 10 + index as u64 * MIX_STEP);
        assert_eq!(frame.samples.len(), MIX_WIDTH);
        assert_eq!(frame.shift_samples, 0.0);
        assert!(frame.samples.iter().any(|s| s[0] != 0.0));
    }
    let width = crate::scope_trigger::width(8_000, 69);
    assert_eq!(feed(&mut stream, 3, 69, 330, width).len(), 1);
}

#[test]
fn graph_windows_share_sample_boundaries_across_subscriptions_and_gaps() {
    let mut a = Stream::new(8_000, true);
    let mut b = Stream::new(8_000, true);
    let early = feed(&mut a, 0, GRAPH_OUTPUT, 0, 327);
    let late = feed(&mut b, 0, GRAPH_OUTPUT, 15, 312);
    assert_eq!(late[0].first_sample, MIX_STEP);
    assert_eq!(early[1].first_sample, late[0].first_sample);
    assert_eq!(early[1].samples, late[0].samples);
    // After the gap the next window starts at 5 steps (335) and ends at 494.
    assert!(feed(&mut b, 0, GRAPH_OUTPUT, 330, 160).is_empty());
    let recovered = feed(&mut b, 0, GRAPH_OUTPUT, 490, 150);
    assert_eq!(recovered[0].first_sample, 5 * MIX_STEP);
}

/// A sub two octaves below the note repeats every four cycles of the note, so a shorter
/// step alternates between its phases.
#[test]
fn pitched_windows_move_by_their_four_cycles() {
    for note in [33, 44, 57, 69] {
        let width = crate::scope_trigger::width(48_000, note);
        assert_eq!(step(48_000, width, false), width, "note {note}");
    }
}

#[test]
fn pitched_graph_tap_acquires_drift_correction_after_silence() {
    let note = 69;
    let width = crate::scope_trigger::width(8_000, note);
    let mut stream = Stream::new(8_000, true);
    for serial in 3..2 * width as u64 {
        if let Some(frame) = stream.sample(Sample {
            stereo: [0.0; 2],
            note,
            epoch: 0,
            serial,
        }) {
            assert_eq!(frame.first_sample, width as u64);
            assert_eq!(frame.shift_samples, 0.0);
        }
    }
    let first_sample = 2 * width as u64;
    let frames = feed(&mut stream, 0, note, first_sample, width * 8);
    assert_eq!(frames.len(), 8);
    assert_eq!(frames[0].first_sample, first_sample);
    assert_eq!(frames[0].note, note);
    assert_eq!(frames[0].samples.len(), width);
    assert_eq!(frames[0].shift_samples, 0.0);
    assert!(frames.iter().any(|frame| frame.shift_samples.abs() > 0.01));
}

/// A new note aligns to the phase of the previous one, as on the selected-plugin scope.
#[test]
fn pitched_graph_tap_keeps_phase_reference_across_note_change() {
    let mut stream = Stream::new(8_000, true);
    let first_width = crate::scope_trigger::width(8_000, 69) as u64;
    let warmed = feed(&mut stream, 0, 69, 0, first_width as usize * 8);
    assert!(!warmed.is_empty());
    let next = feed(
        &mut stream,
        0,
        70,
        first_width * 8,
        crate::scope_trigger::width(8_000, 70) * 4,
    );
    assert_ne!(next[0].shift_samples, 0.0);
}

fn feed(stream: &mut Stream, epoch: u64, note: u8, serial: u64, count: usize) -> Vec<Display> {
    (0..count)
        .filter_map(|i| {
            let t = (serial + i as u64) as f64 / 8_000.0;
            let v = (t * std::f64::consts::TAU * 440.0).sin() as f32 * 0.25;
            stream.sample(Sample {
                stereo: [v, -v * 0.5],
                note,
                epoch,
                serial: serial + i as u64,
            })
        })
        .collect()
}

#[test]
fn every_four_cycle_window_is_consumed_without_repaint_clock_or_amplitude_scaling() {
    let mut stream = Stream::new(8_000, false);
    let width = crate::scope_trigger::width(8_000, 69);
    let first = feed(&mut stream, 1, 69, 0, width - 1);
    assert!(first.is_empty());
    let frames = feed(&mut stream, 1, 69, (width - 1) as u64, width * 3 + 1);
    assert_eq!(frames.len(), 4);
    for (frame_id, frame) in frames.iter().enumerate() {
        assert_eq!(frame.samples.len(), width);
        for (i, v) in frame.samples.iter().enumerate() {
            let expected = ((frame_id * width + i) as f64 / 8_000.0 * std::f64::consts::TAU * 440.0)
                .sin() as f32
                * 0.25;
            assert_eq!(*v, [expected, -expected * 0.5]);
        }
    }
}

#[test]
fn note_change_discards_partial_tail_and_gap_discards_phase_reference() {
    let mut stream = Stream::new(8_000, false);
    let width = crate::scope_trigger::width(8_000, 69);
    feed(&mut stream, 1, 69, 0, width + 7);
    let next_width = crate::scope_trigger::width(8_000, 72);
    assert!(feed(&mut stream, 2, 72, (width + 7) as u64, next_width - 1).is_empty());
    assert_eq!(
        feed(&mut stream, 2, 72, (width + next_width + 6) as u64, 1).len(),
        1
    );
    let after_gap = feed(&mut stream, 2, 72, 2_000, next_width);
    assert_eq!(after_gap.len(), 1);
    assert_eq!(after_gap[0].shift_samples, 0.0);
}
