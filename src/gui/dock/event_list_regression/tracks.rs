//! The event list's track switched with `Ctrl+→`/`Ctrl+←` while the pane has focus, through
//! every track the pane can follow, from the last on to the first and back; the cursor keeps
//! its timeline tick.
use super::super::harness::{Harness, DEFAULT};
use super::keys::{cursor, press, At};
use super::playing::numbers;
use super::{INSTANCE, NAME, NOTES, ROWS};
use eframe::egui::{self, PointerButton};

/// `long` is the track the pane shows now and `listed` the imported track; both have a row at
/// tick 0. Returns the number of switches.
pub(super) fn check(harness: &mut Harness, long: &str, listed: &str) -> Result<usize, String> {
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    let snapshot = harness.editor.timeline.as_ref().ok_or("No timeline")?;
    let view = snapshot.project();
    let ids: Vec<String> = super::super::super::clip_panes::tracks(Some(&view))
        .into_iter()
        .map(|track| track.track_id)
        .collect();
    let shown = |harness: &Harness| harness.editor.clip_panes.track(&key).map(str::to_owned);
    if shown(harness).as_deref() != Some(long) {
        return Err(format!("The pane shows {:?}, not {long}", shown(harness)));
    }
    let mut index =
        (ids.iter().position(|id| id == long)).ok_or(format!("{long} is not in {ids:?}"))?;

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    press(harness, "Ctrl+ArrowRight")?;
    if shown(harness).as_deref() != Some(long) {
        return Err("Ctrl+ArrowRight with the editor focused switched the track".into());
    }

    // The long track's even rows are note-offs, so the click sounds nothing whatever row
    // playing left on top; `Home` sounds C4 (`scripts/e2e.py` counts it).
    let numbers = numbers(harness);
    let off = numbers.iter().find(|(number, _)| number % 2 == 0);
    let (_, row) = *off.ok_or("No note-off row to click")?;
    harness.click(row.center(), PointerButton::Primary);
    press(harness, "Home")?;
    let mut visited = 0;
    let count = ids.len();
    // Forward once round; back past the first to the last and on to the first, where the
    // checks after this one expect the pane.
    for (key, forward) in [("Ctrl+ArrowRight", true), ("Ctrl+ArrowLeft", false)] {
        let presses = match forward {
            true => count,
            false => index + count,
        };
        for _ in 0..presses {
            press(harness, key)?;
            index = match forward {
                true => (index + 1) % count,
                false => (index + count - 1) % count,
            };
            visited += 1;
            let expected = &ids[index];
            if shown(harness).as_ref() != Some(expected) {
                return Err(format!(
                    "After {key}: the pane shows {:?}, not {expected}",
                    shown(harness)
                ));
            }
            if expected == listed {
                listed_rows(harness, key)?;
            }
            if expected == long || expected == listed {
                let rows = if expected == listed { ROWS } else { 128 };
                match cursor(harness, rows)? {
                    Some(At::Row(0)) => {}
                    found => {
                        return Err(format!(
                            "After {key} to {expected}: the cursor is {found:?}, not on row 0"
                        ))
                    }
                }
            }
        }
    }
    Ok(visited)
}

/// The imported track's notes are the rows now.
fn listed_rows(harness: &Harness, key: &str) -> Result<(), String> {
    let missing: Vec<_> = NOTES
        .iter()
        .filter(|(note, _)| harness.text_rects(note).is_empty())
        .collect();
    match missing.is_empty() {
        true => Ok(()),
        false => Err(format!("After {key}: notes not listed {missing:?}")),
    }
}
