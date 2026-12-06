//! Notes heard from the event list on the track's instrument, each until its length passes: a
//! click sounds the note-ons at the row's tick and a move by rows the landing note-on.
//! `Enter` and `Shift+Enter` on a note-on sound nothing, nor does `Enter` in the focused
//! editor. Landing on a row with no note-on stops the notes. Every note reaches the instrument
//! with its own velocity and channel, also when `h` plays the measure.
use super::keys::press;
use super::playing::numbers;
use super::{INSTANCE, NAME};
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, PointerButton};
use std::time::{Duration, Instant};

/// The rows of the `audition notes` cell: three note-ons at tick 0, CC7, three note-offs,
/// then D4's note-on and note-off.
const ROWS: usize = 9;
/// The keys from D4 down to CC7, each with the notes it sounds, then `j` lands on CC7.
const TO_CC: [(&str, &[u8]); 3] = [("Home", &[60]), ("j", &[64]), ("j", &[67])];
/// An eighth at 120 BPM.
const LENGTH: Duration = Duration::from_millis(250);
/// How long a row that is no note-on is watched for notes.
const QUIET: Duration = Duration::from_millis(300);

/// A Note On at the instrument's input: note, velocity in 7 bits, channel.
type NoteOn = (u8, u8, u8);
/// The note-ons of the `audition notes` cell.
const C4: NoteOn = (60, 30, 0);
const E4: NoteOn = (64, 120, 0);
const G4: NoteOn = (67, 100, 0);
const D4: NoteOn = (62, 64, 3);
/// The Note Ons received, by the step that sounds them, each in any order: the click, `Home`,
/// `j`, `j`, `End k`, then [`TO_CC`], and last `h`, which plays measure 1.
const RECEIVED: [&[NoteOn]; 10] = [
    &[C4, E4, G4],
    &[C4],
    &[E4],
    &[G4],
    &[D4],
    &[C4],
    &[E4],
    &[G4],
    &[C4, E4, G4],
    &[D4],
];

/// Returns the sounds checked.
pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<usize, String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("audition notes")?)?;
    let track = control.eval(script.cell("audition track")?, "E2E: audition track")?;
    let track: String = serde_json::from_str(&track).map_err(|e| format!("{track}: {e}"))?;
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        let last = numbers(harness).iter().map(|(number, _)| *number).max();
        let shown = harness.editor.clip_panes.track(&key) == Some(track.as_str());
        if shown && last == Some(ROWS) && !harness.text_rects("D4").is_empty() {
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "{track}'s {ROWS} rows are not listed (last {last:?})"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
    let (_, row) = *numbers(harness).first().ok_or("No row to click")?;
    harness.click(row.center(), PointerButton::Primary);
    let pressed = Instant::now();
    sounded(harness, script, "a click", pressed, &[60, 64, 67])?;

    let mut heard = 1;
    for (keys, expected) in [
        (&["Home"][..], &[60][..]),
        (&["j"], &[64]),
        (&["j"], &[67]),
        // `End` lands on D4's note-off.
        (&["End", "k"], &[62]),
    ] {
        for key in keys {
            press(harness, key)?;
        }
        let pressed = Instant::now();
        sounded(harness, script, &keys.join(" "), pressed, expected)?;
        heard += 1;
    }
    for key in ["Enter", "Shift+Enter"] {
        press(harness, key)?;
        quiet(harness, script, &format!("{key} on D4"))?;
    }
    // Each key once the one before has sounded: keys pressed in successive frames lose
    // note-ons on the way to the instrument.
    for (key, expected) in TO_CC {
        press(harness, key)?;
        wait_notes(harness, script, key, expected)?;
    }
    press(harness, "j")?;
    // G4 from the `j` before stops on landing, before its length passes.
    let pressed = Instant::now();
    wait_notes(harness, script, "landing on CC7", &[])?;
    if pressed.elapsed() >= LENGTH - Duration::from_millis(50) {
        return Err(format!(
            "Landing on CC7 left the notes sounding {:?}",
            pressed.elapsed()
        ));
    }
    // From CC7, `h` lands on the first row and plays measure 1.
    press(harness, "h")?;
    received(harness, script)?;

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let lines = |code: &str| code.matches('\n').count();
    let was = lines(&harness.editor.code);
    press(harness, "Enter")?;
    if lines(&harness.editor.code) != was + 1 {
        return Err("Enter with the editor focused did not reach the editor".into());
    }
    quiet(harness, script, "Enter with the editor focused")?;
    Ok(heard)
}

/// Waits for every Note On of [`RECEIVED`] and the end of the measure `h` plays, then checks
/// them.
fn received(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let expected: usize = RECEIVED.iter().map(|step| step.len()).sum();
    let deadline = Instant::now() + Duration::from_secs(6);
    let ons = loop {
        harness.frame(DEFAULT, vec![]);
        let control = harness.editor.control.as_mut().unwrap();
        let text = control.eval(script.cell("auditioned notes")?, "E2E: auditioned notes")?;
        // A cell gives a zero as `0.0`.
        let ons: Vec<[f64; 3]> = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
        let ons: Vec<NoteOn> = ons
            .iter()
            .map(|on| (on[0] as u8, on[1] as u8, on[2] as u8))
            .collect();
        let playing = control.eval(script.cell("playing")?, "E2E: playing")?;
        if ons.len() >= expected && playing == "false" {
            break ons;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "The instrument received {ons:?} (playing {playing}), not {RECEIVED:?}"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut rest = &ons[..];
    for step in RECEIVED {
        let (got, after) = rest.split_at(step.len().min(rest.len()));
        let (mut got, mut want) = (got.to_vec(), step.to_vec());
        got.sort_unstable();
        want.sort_unstable();
        if got != want {
            return Err(format!("The instrument received {ons:?}, not {RECEIVED:?}"));
        }
        rest = after;
    }
    match rest {
        [] => Ok(()),
        _ => Err(format!("The instrument received {ons:?}, not {RECEIVED:?}")),
    }
}

/// The held notes become `expected` and go silent once their length has passed since
/// `pressed`.
fn sounded(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    pressed: Instant,
    expected: &[u8],
) -> Result<(), String> {
    wait_notes(harness, script, what, expected)?;
    wait_notes(harness, script, what, &[])?;
    let sounded = pressed.elapsed();
    if sounded < LENGTH - Duration::from_millis(50) || sounded > LENGTH * 6 {
        return Err(format!(
            "After {what}: the notes sounded {sounded:?}, not {LENGTH:?}"
        ));
    }
    Ok(())
}

/// The instrument's held notes, low to high.
fn held(harness: &mut Harness, script: &Script) -> Result<Vec<u8>, String> {
    let control = harness.editor.control.as_mut().unwrap();
    let notes = control.eval(script.cell("held notes")?, "E2E: held notes")?;
    let mut notes: Vec<u8> = serde_json::from_str(&notes).map_err(|e| format!("{notes}: {e}"))?;
    notes.sort_unstable();
    Ok(notes)
}

/// Draws a frame every 20 ms until the held notes are `expected`, for at most two seconds.
fn wait_notes(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    expected: &[u8],
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        harness.frame(DEFAULT, vec![]);
        let notes = held(harness, script)?;
        if notes == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "After {what}: held notes {notes:?}, not {expected:?}"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// No note is held for [`QUIET`].
fn quiet(harness: &mut Harness, script: &Script, what: &str) -> Result<(), String> {
    let until = Instant::now() + QUIET;
    while Instant::now() < until {
        harness.frame(DEFAULT, vec![]);
        let notes = held(harness, script)?;
        if !notes.is_empty() {
            return Err(format!("After {what}: notes {notes:?} are held"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
