//! The cursor's pitch among the shown rows, and row labels.
use crate::ump::Note;

pub const MIDDLE_C: u8 = 60;

/// The shown row nearest to `pitch`, the lower one on a tie.
pub fn nearest(rows: &[u8], pitch: u8) -> Option<u8> {
    rows.iter().copied().min_by_key(|&p| (p.abs_diff(pitch), p))
}

/// The pitch `delta` rows below `pitch` (rows run highest first), stopping at either end.
pub fn move_row(rows: &[u8], pitch: u8, delta: isize) -> Option<u8> {
    let at = rows.iter().position(|&p| p == pitch).unwrap_or(0);
    rows.get(
        at.saturating_add_signed(delta)
            .min(rows.len().saturating_sub(1)),
    )
    .copied()
}

/// The shown row nearest to one octave above or below `pitch`.
pub fn octave(rows: &[u8], pitch: u8, up: bool) -> Option<u8> {
    let target = if up {
        pitch.saturating_add(12).min(127)
    } else {
        pitch.saturating_sub(12)
    };
    nearest(rows, target)
}

/// The first cursor: the shown row nearest the middle of the clip's lowest and highest
/// notes, or nearest C4 without notes.
pub fn initial_pitch(rows: &[u8], notes: &[Note]) -> Option<u8> {
    let low = notes.iter().map(|n| n.pitch).min();
    let high = notes.iter().map(|n| n.pitch).max();
    let pitch = match (low, high) {
        (Some(low), Some(high)) => low + (high - low) / 2,
        _ => MIDDLE_C,
    };
    nearest(rows, pitch)
}

/// English note name, middle C (60) being C4.
pub fn name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(pitch % 12)],
        i32::from(pitch / 12) - 1
    )
}

pub fn black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}
