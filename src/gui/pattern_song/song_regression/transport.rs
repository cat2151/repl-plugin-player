//! `▶` and `■` take turns left of `+`: while the Song plays, `■` is drawn and stops it, its
//! clips staying; `▶` is drawn again and plays the Song from measure 1, its first measure
//! heard. While a pattern is auditioned, `▶` stays.
use super::{beside, cell, hear, press_play, C4, E4};
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{FontId, PointerButton, Rect};

const STOP: &str = "■";
const PLAY: &str = "▶";

/// Called while the Song plays from measure 1, `C4` and `E4` sounding in it.
pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let drawable = harness
        .ctx
        .fonts_mut(|fonts| fonts.has_glyph(&FontId::proportional(14.0), '■'));
    if !drawable {
        return Err(format!("No font draws {STOP}"));
    }
    harness.settle(DEFAULT);
    let stop = shown(harness, STOP)?;
    if beside(harness, PLAY, "+").is_ok() {
        return Err(format!(
            "{PLAY} is drawn beside {STOP} while the Song plays"
        ));
    }
    let clips = song_clips(harness);
    harness.click(stop.center(), PointerButton::Primary);
    if cell(harness, script, "is playing")? != false {
        return Err(format!("{STOP} left the timeline playing"));
    }
    shown(harness, PLAY)?;
    if beside(harness, STOP, "+").is_ok() {
        return Err(format!("{STOP} stays drawn after the Song stopped"));
    }
    if song_clips(harness) != clips {
        return Err(format!(
            "{STOP} changed the Song's clips from {clips:?} to {:?}",
            song_clips(harness)
        ));
    }
    cell(harness, script, "trace the plugin input")?;
    press_play(harness)?;
    let playhead = cell(harness, script, "playhead seconds")?;
    let started = playhead
        .as_f64()
        .ok_or(format!("No playhead: {playhead}"))?;
    // Measure 1 lasts 2 s at the case's tempo of 120.
    if !(0.0..1.0).contains(&started) {
        return Err(format!("{PLAY} after {STOP} started at {started} s"));
    }
    hear(harness, script, &[C4, E4])?;
    shown(harness, STOP).map(|_| ())
}

/// Called while a pattern is auditioned: the timeline plays, and `▶` stays.
pub(super) fn audition_keeps_play(harness: &mut Harness, script: &Script) -> Result<(), String> {
    if cell(harness, script, "is playing")? != true {
        return Err("The audition is not playing".into());
    }
    harness.settle(DEFAULT);
    shown(harness, PLAY)?;
    match beside(harness, STOP, "+") {
        Ok(_) => Err(format!("{STOP} is drawn while a pattern is auditioned")),
        Err(_) => Ok(()),
    }
}

/// The button `symbol` left of the Song's `+`.
pub(super) fn shown(harness: &Harness, symbol: &str) -> Result<Rect, String> {
    let plus = beside(harness, symbol, "+")?;
    (harness.text_rects(symbol).into_iter())
        .find(|r| (r.center().y - plus.center().y).abs() < r.height() / 2.0)
        .ok_or(format!("No {symbol} in the Song pane"))
}

fn song_clips(harness: &Harness) -> Vec<String> {
    let song = harness.editor.pattern_song.state.song.iter();
    song.flat_map(|s| &s.clips).map(|c| c.id.clone()).collect()
}
