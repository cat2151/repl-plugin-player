//! Notes an edit cut while the plugin may hold them. UAPMD sends no Note Off for a note
//! that leaves the clip, or whose end moves behind the position it has played (ADR 0051).
use super::context::{Clip, Context};
use ::step_sequencer as seq;
use serde_json::{json, Value};

/// How far past the reported playhead UAPMD may already have delivered the clip's events:
/// the audio blocks it rendered before the playhead moved, and the time of the call.
const DELIVERED_AHEAD_SECONDS: f64 = 0.1;

/// One Note Off per note that sounded or may have been delivered and that the edit removed,
/// or whose end it moved to a place the playback may already have passed.
pub fn note_offs(clip: &Clip, after: &[seq::Event], context: &Context) -> Vec<Value> {
    let view = &context.view;
    if !view.playing {
        return Vec::new();
    }
    let ahead = view.beat(view.seconds(view.playhead) + DELIVERED_AHEAD_SECONDS);
    // A loop wraps the delivered span back to its start.
    let mut spans = vec![(view.playhead, ahead)];
    if let (Some(start), Some(end)) = (view.loop_start, view.loop_end) {
        if view.playhead < end && ahead > end {
            spans = vec![(view.playhead, end), (start, start + ahead - end)];
        }
    }
    let spans: Vec<(i64, i64)> = (spans.into_iter())
        .map(|(from, to)| (clip.grid.tick(from), clip.grid.tick(to)))
        .collect();
    let after = seq::notes(after);
    let mut offs = Vec::new();
    for note in seq::notes(&clip.events) {
        let (start, end) = (note.start as i64, note.end as i64);
        let Some(&(_, to)) = spans.iter().find(|&&(from, to)| start < to && end > from) else {
            continue;
        };
        let kept = after.iter().find(|n| {
            (n.pitch, n.group, n.channel, n.start)
                == (note.pitch, note.group, note.channel, note.start)
        });
        if kept.is_none_or(|n| n.end < note.end && (n.end as i64) < to) {
            offs.push(json!({"pitch":note.pitch, "group":note.group, "channel":note.channel}));
        }
    }
    offs
}
