//! Notes mode: a channel voice UMP read as cat-smf-editor names it (`Modulation 64`), and a run
//! of such rows folded into one. A MIDI 2.0 value keeps its top 7 bits, as velocity does.
use super::cells::{note_name, raw};
use repl_extension_api::clips::Event;

/// A message's kind and value, as the row shows them.
#[derive(Debug, PartialEq, Eq)]
struct Message {
    kind: String,
    value: Option<String>,
}

impl Message {
    fn new(kind: impl Into<String>, value: Option<String>) -> Self {
        Self {
            kind: kind.into(),
            value,
        }
    }

    fn text(&self) -> String {
        match &self.value {
            Some(value) => format!("{} {value}", self.kind),
            None => self.kind.clone(),
        }
    }
}

/// The row text of `words`: its message, or its bytes when it is none this reads.
pub fn text(words: &[u32]) -> String {
    message(words).map_or_else(|| raw(words), |message| message.text())
}

/// The row text of a folded run of `events`: the kinds in order with the count, and for one
/// kind of numbers their lowest and highest.
pub fn folded<'a>(events: impl Iterator<Item = &'a Event>) -> String {
    let messages: Vec<Message> = events
        .map(|event| message(&event.words).unwrap_or_else(|| Message::new(raw(&event.words), None)))
        .collect();
    let mut kinds: Vec<&str> = vec![];
    for message in &messages {
        if !kinds.contains(&message.kind.as_str()) {
            kinds.push(&message.kind);
        }
    }
    let count = messages.len();
    let values: Option<Vec<i32>> = (messages.iter())
        .map(|message| message.value.as_ref()?.parse().ok())
        .collect();
    let range = values.and_then(|values| Some((*values.iter().min()?, *values.iter().max()?)));
    match (kinds.as_slice(), range) {
        ([kind], Some((min, max))) => format!("{kind} ×{count} (min:{min}, max:{max})"),
        _ => format!("{} ×{count}", kinds.join(", ")),
    }
}

/// A channel voice message of MIDI 1.0 (`2`) or 2.0 (`4`), read; none for any other.
fn message(words: &[u32]) -> Option<Message> {
    let first = *words.first()?;
    let kind = first >> 28;
    let status = (first >> 20) & 0xf;
    let channel = (first >> 16) & 0xf;
    let index = ((first >> 8) & 0x7f) as u8;
    let data = (first & 0x7f) as u8;
    // A value or velocity in 7 bits, pitch bend in 14, and the program.
    let (value, bend, program) = match kind {
        2 => (data, u32::from(index) | u32::from(data) << 7, index),
        4 => {
            let second = *words.get(1)?;
            (
                (second >> 25) as u8,
                second >> 18,
                ((second >> 24) & 0x7f) as u8,
            )
        }
        _ => return None,
    };
    let off = Message::new(format!("Note Off {}", note_name(index)), None);
    let number = |number: u8| Some(number.to_string());
    let found = match status {
        0x8 => off,
        // A MIDI 1.0 note-on with velocity 0 is a note-off.
        0x9 if kind == 2 && value == 0 => off,
        0x9 => Message::new(format!("Note On {}", note_name(index)), number(value)),
        0xa => Message::new(format!("Poly pressure {}", note_name(index)), number(value)),
        0xb => controller(index, value),
        0xc => Message::new("Program", number(program)),
        0xd => Message::new("Channel pressure", number(value)),
        0xe => Message::new("Pitch Bend", Some((bend as i32 - 8192).to_string())),
        _ => return None,
    };
    Some(match channel {
        0 => found,
        channel => Message::new(format!("{} ch{}", found.kind, channel + 1), found.value),
    })
}

/// A control change, with cat-smf-editor's names; a switch is `on` or `off`.
fn controller(index: u8, value: u8) -> Message {
    let name = cc_name(index);
    if (64..=69).contains(&index) || index == 122 {
        let state = if value >= 64 { "on" } else { "off" };
        return Message::new(name.unwrap_or("Switch"), Some(state.into()));
    }
    match name {
        Some(name) if matches!(index, 120 | 123 | 124 | 125 | 127) => Message::new(name, None),
        Some(name) => Message::new(name, Some(value.to_string())),
        None => Message::new(format!("CC {index} ="), Some(value.to_string())),
    }
}

/// cat-smf-editor's names of the controllers.
fn cc_name(controller: u8) -> Option<&'static str> {
    Some(match controller {
        0 => "Bank Select MSB",
        1 => "Modulation",
        2 => "Breath",
        4 => "Foot",
        5 => "Portamento time",
        6 => "Data Entry MSB",
        7 => "Volume",
        8 => "Balance",
        10 => "Pan",
        11 => "Expression",
        32 => "Bank Select LSB",
        38 => "Data Entry LSB",
        64 => "Sustain",
        65 => "Portamento",
        66 => "Sostenuto",
        67 => "Soft pedal",
        68 => "Legato",
        69 => "Hold 2",
        71 => "Resonance",
        72 => "Release time",
        73 => "Attack time",
        74 => "Brightness",
        84 => "Portamento control",
        91 => "Reverb send",
        93 => "Chorus send",
        96 => "Data increment",
        97 => "Data decrement",
        98 => "NRPN LSB",
        99 => "NRPN MSB",
        100 => "RPN LSB",
        101 => "RPN MSB",
        120 => "All Sound Off",
        121 => "Reset All Controllers",
        122 => "Local Control",
        123 => "All Notes Off",
        124 => "Omni Off",
        125 => "Omni On",
        126 => "Mono",
        127 => "Poly",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(words: &[u32]) -> Event {
        Event {
            beat: 0.0,
            tick: None,
            words: words.to_vec(),
            length: None,
            off: None,
        }
    }

    #[test]
    fn channel_voice_messages_read_as_cat_smf_editor_names_them() {
        assert_eq!(text(&[0x40B0_0100, 0x0000_0000]), "Modulation 0");
        assert_eq!(text(&[0x40B0_0100, 0xFE00_0000]), "Modulation 127");
        assert_eq!(text(&[0x20B1_0740]), "Volume ch2 64");
        assert_eq!(text(&[0x20B0_4040]), "Sustain on");
        assert_eq!(text(&[0x20B0_037F]), "CC 3 = 127");
        assert_eq!(text(&[0x40E0_0000, 0x8000_0000]), "Pitch Bend 0");
        assert_eq!(text(&[0x40C0_0000, 0x0500_0000]), "Program 5");
        assert_eq!(text(&[0x4080_4000, 0]), "Note Off E4");
        // Not a channel voice message: its bytes.
        assert_eq!(text(&[0x1000_0000]), "10 00 00 00");
    }

    #[test]
    fn a_run_reads_as_its_kinds_and_count() {
        let cc = |index: u32, value: u32| event(&[0x40B0_0000 | index << 8, value << 25]);
        assert_eq!(
            folded([cc(1, 64), cc(1, 127), cc(1, 0)].iter()),
            "Modulation ×3 (min:0, max:127)"
        );
        assert_eq!(
            folded([cc(1, 0), cc(7, 100), cc(1, 3)].iter()),
            "Modulation, Volume ×3"
        );
        // A switch is on or off, not a number.
        assert_eq!(
            folded([event(&[0x20B0_4040]), event(&[0x20B0_4000])].iter()),
            "Sustain ×2"
        );
    }
}
