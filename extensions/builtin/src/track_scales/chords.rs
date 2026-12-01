use super::{Scale, STEPS};
use repl_extension_api::clips::TrackPitches;
use std::sync::LazyLock;

const MAJOR: [&str; 14] = [
    "I",
    "IIm",
    "IIIm",
    "IV",
    "V",
    "VIm",
    "VIIdim",
    "IM7",
    "IIm7",
    "IIIm7",
    "IVM7",
    "V7",
    "VIm7",
    "VIIm7(b5)",
];
const MINOR: [&str; 14] = [
    "Im", "IIdim", "bIII", "IVm", "Vm", "bVI", "bVII", "Im7", "IIm7(b5)", "bIIIM7", "IVm7", "Vm7",
    "bVIM7", "bVII7",
];

const BASS_DEGREES: [&str; 12] = [
    "I", "bII", "II", "bIII", "III", "IV", "#IV", "V", "bVI", "VI", "bVII", "VII",
];

struct Chord {
    label: &'static str,
    classes: u16,
    root: usize,
}

static CANDIDATES: LazyLock<[Vec<Chord>; 2]> = LazyLock::new(|| {
    std::array::from_fn(|mode| {
        let labels = [MAJOR, MINOR][mode];
        labels
            .into_iter()
            .zip(STEPS[mode].into_iter().cycle())
            .filter_map(
                |(label, root)| match cmrt_chord::chord_notes(label, "C").as_deref() {
                    Ok([notes]) => Some(Chord {
                        label,
                        classes: notes.iter().fold(0, |mask, note| mask | 1 << (note % 12)),
                        root,
                    }),
                    other => {
                        eprintln!("Track Scales: cannot generate the chord {label}: {other:?}");
                        None
                    }
                },
            )
            .collect()
    })
});

pub(super) fn matching(scale: Scale, active: u16) -> Option<&'static str> {
    exact_match(scale, active).map(|chord| chord.label)
}

fn exact_match(scale: Scale, active: u16) -> Option<&'static Chord> {
    if !matches!(active.count_ones(), 3 | 4) {
        return None;
    }
    // Transpose the active notes to C in the low 12 bits.
    let relative = ((active >> scale.root) | (active << (12 - scale.root))) & 0x0fff;
    CANDIDATES[usize::from(scale.minor)]
        .iter()
        .find(|chord| relative == chord.classes)
}

pub(super) fn project(
    scale: Scale,
    tracks: &[TrackPitches],
    bass: Option<usize>,
) -> Option<String> {
    if let Some(index) = bass {
        if let Some(lowest) = tracks[index].active_lowest {
            let upper = tracks
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .fold(0, |classes, (_, track)| classes | track.active_classes);
            if let Some(chord) = exact_match(scale, upper) {
                let bass = (usize::from(lowest) + 12 - scale.root) % 12;
                return Some(if bass == chord.root {
                    chord.label.to_owned()
                } else {
                    format!("{}/{}", chord.label, BASS_DEGREES[bass])
                });
            }
        }
    }
    let all = tracks
        .iter()
        .fold(0, |classes, track| classes | track.active_classes);
    matching(scale, all).map(str::to_owned)
}
