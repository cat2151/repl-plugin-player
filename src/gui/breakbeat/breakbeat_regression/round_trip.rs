//! The MML the pattern's clip is written as: each phrase of the cell `round trip` goes from
//! MML into a clip and back, and the SMFs of both MMLs hold the same notes and tempos. The
//! SMFs are read here with `midly`, apart from the JS that reads the clip.
use super::cell;
use crate::{e2e_script::Script, gui::dock::harness::Harness};
use midly::{MetaMessage, MidiMessage, Smf, TrackEventKind};
use serde_json::Value;

/// A note's tick, key, length in ticks and velocity.
type Note = (u32, u8, u32, u8);
/// A tick and the microseconds per quarter from there on.
type Tempo = (u32, u32);

/// The notes and the tempos of `mml`'s SMF, in order.
fn smf(mml: &str) -> Result<(Vec<Note>, Vec<Tempo>), String> {
    let bytes = mmlabc_to_smf::mml_to_smf_bytes(mml).map_err(|e| format!("{mml}: {e}"))?;
    let smf = Smf::parse(&bytes).map_err(|e| format!("{mml}: {e}"))?;
    let (mut notes, mut tempos) = (Vec::new(), Vec::new());
    for track in &smf.tracks {
        let mut tick = 0;
        let mut held: Vec<(u8, u8, usize)> = Vec::new();
        for event in track {
            tick += u32::from(event.delta);
            match event.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(tempo)) => {
                    tempos.push((tick, tempo.into()));
                }
                TrackEventKind::Midi { channel, message } => match message {
                    MidiMessage::NoteOn { key, vel } if vel > 0 => {
                        held.push((channel.into(), key.into(), notes.len()));
                        notes.push((tick, key.into(), 0, vel.into()));
                    }
                    MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                        let off = (u8::from(channel), u8::from(key));
                        if let Some(at) = held.iter().position(|h| (h.0, h.1) == off) {
                            let note: &mut Note = &mut notes[held.remove(at).2];
                            note.2 = tick - note.0;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
    notes.sort_unstable();
    tempos.sort_unstable();
    Ok((notes, tempos))
}

/// Adds a clip for each phrase and leaves the tempos of the last one on the timeline, so it
/// comes after the checks that play.
pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let phrases = cell(harness, script, "round trip")?;
    let phrases = phrases.as_array().filter(|phrases| !phrases.is_empty());
    for phrase in phrases.ok_or("No phrases went round")? {
        let text = |key: &str| phrase[key].as_str().ok_or(format!("No {key}: {phrase}"));
        let (before, after) = (smf(text("mml")?)?, smf(text("written")?)?);
        if before.0.is_empty() || before != after || phrase["end"] != phrase["writtenEnd"] {
            return Err(format!("{phrase}: {before:?} became {after:?}"));
        }
        // Written again from the MML written, nothing changes: an idle pattern is not an edit.
        if phrase["again"] != phrase["written"] || phrase["end"] == Value::Null {
            return Err(format!("{phrase}: written again it differs"));
        }
    }
    Ok(())
}
