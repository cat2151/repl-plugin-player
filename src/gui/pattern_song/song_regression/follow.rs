//! While the Song plays measure 3, the Event List showing track 0 marks the row of the
//! placement there: the playing mark is on a row of measure 3, `3:1:0` with `second`'s E4.
use super::{control, show::texts_in};
use crate::e2e_script::Script;
use crate::gui::clip_panes::event_list_regression::playing::marked_rows;
use crate::gui::dock::harness::{Harness, DEFAULT};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// The playhead's seconds while measure 3 sounds at the case's tempo of 120.
const MEASURE_3: Range<f64> = 4.0..6.0;

/// Reads the timeline and draws a frame every 20 ms while the playhead is in measure 3, until
/// the mark is on `mbt`'s row with `note`. A mark on a row outside measure 3 fails.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    mbt: &str,
    note: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let (mut seen, mut first) = (vec![], None);
    loop {
        let before = playhead(harness, script)?;
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        let after = playhead(harness, script)?;
        let first = *first.get_or_insert(before);
        if !MEASURE_3.contains(&before) || !MEASURE_3.contains(&after) {
            return Err(format!(
                "The playhead went from {first} s out of measure 3 ({before}..{after} s) \
                 before the Event List marked {mbt} {note}; marked rows: {seen:?}"
            ));
        }
        for row in marked_rows(harness) {
            let texts = texts_in(harness, row);
            let measure = texts.iter().find(|t| t.split(':').count() == 3);
            if measure.is_some_and(|m| !m.starts_with("3:")) {
                return Err(format!(
                    "At {before}..{after} s the Event List marks {texts:?}, outside measure 3"
                ));
            }
            if texts.iter().any(|t| t == mbt) && texts.iter().any(|t| t == note) {
                return Ok(());
            }
            seen.push(texts);
        }
        if Instant::now() >= deadline {
            return Err(format!("No mark on {mbt} {note}; marked rows: {seen:?}"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn playhead(harness: &mut Harness, script: &Script) -> Result<f64, String> {
    let title = "playhead seconds";
    let output = control(harness)?.eval(script.cell(title)?, title)?;
    output
        .trim()
        .parse()
        .map_err(|e| format!("No playhead in {output:?}: {e}"))
}
