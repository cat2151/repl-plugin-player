//! Notes an edit cut while the instrument may hold them. UAPMD sends no Note Off for a note
//! that leaves the clip, or whose end moves behind the position it has played (ADR 0051).
use super::Listen;
use step_sequencer as seq;

/// The pattern's ticks the playback may already have delivered: `ahead` ticks from the
/// playhead's tick `at`, wrapping from the pattern's `end` back to its start as a loop does.
pub fn delivered(at: u64, ahead: u64, end: u64) -> Vec<(u64, u64)> {
    let to = at + ahead;
    if to <= end || end == 0 {
        return vec![(at, to)];
    }
    vec![(at, end), (0, (to - end).min(end))]
}

/// One Note Off per note of `before` that sounds in one of `spans` and that `after` removed,
/// or whose end it moved before the end of that span.
pub fn note_offs(before: &[seq::Event], after: &[seq::Event], spans: &[(u64, u64)]) -> Vec<Listen> {
    let after = seq::notes(after);
    let mut offs = Vec::new();
    for note in seq::notes(before) {
        let Some(&(_, to)) = (spans.iter()).find(|&&(from, to)| note.start < to && note.end > from)
        else {
            continue;
        };
        let kept = after.iter().find(|n| {
            (n.pitch, n.group, n.channel, n.start)
                == (note.pitch, note.group, note.channel, note.start)
        });
        if kept.is_none_or(|n| n.end < note.end && n.end < to) {
            offs.push(Listen {
                pitch: note.pitch,
                group: note.group,
                channel: note.channel,
            });
        }
    }
    offs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitch: u32, start: u64, end: u64) -> [seq::Event; 2] {
        [
            seq::Event {
                tick: start,
                words: vec![0x4090_0000 | pitch << 8, 0xc800_0000],
            },
            seq::Event {
                tick: end,
                words: vec![0x4080_0000 | pitch << 8, 0],
            },
        ]
    }

    fn off(pitch: u8) -> Listen {
        Listen {
            pitch,
            group: 0,
            channel: 0,
        }
    }

    #[test]
    fn a_loop_wraps_the_delivered_ticks_to_the_pattern_start() {
        assert_eq!(delivered(100, 50, 1920), [(100, 150)]);
        assert_eq!(delivered(1900, 50, 1920), [(1900, 1920), (0, 30)]);
    }

    #[test]
    fn a_removed_note_under_the_playhead_is_cut_and_one_elsewhere_is_not() {
        let before: Vec<_> = (note(60, 0, 120).into_iter())
            .chain(note(64, 960, 1080))
            .collect();
        let spans = delivered(60, 30, 1920);
        assert_eq!(note_offs(&before, &[], &spans), [off(60)]);
        // Across the loop's end: the note at the pattern's start may already be delivered.
        assert_eq!(
            note_offs(&before, &[], &delivered(1910, 30, 1920)),
            [off(60)]
        );
        assert_eq!(note_offs(&before, &[], &delivered(500, 30, 1920)), []);
    }

    #[test]
    fn a_note_shortened_behind_the_playhead_is_cut_and_one_lengthened_is_not() {
        let before = note(60, 0, 480);
        let spans = delivered(200, 30, 1920);
        assert_eq!(note_offs(&before, &note(60, 0, 120), &spans), [off(60)]);
        assert_eq!(note_offs(&before, &note(60, 0, 960), &spans), []);
        // Still ahead of the playback: its new Note Off sounds in time.
        assert_eq!(note_offs(&before, &note(60, 0, 360), &spans), []);
    }
}
