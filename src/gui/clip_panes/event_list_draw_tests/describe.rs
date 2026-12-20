//! The Notes mode row text the builtin DLL reads from UMP words.
use repl_extension_api::clips::Event;

/// The builtin DLL's `symbol`.
///
/// # Safety
/// `T` must be the signature the DLL exports `symbol` with.
unsafe fn builtin<T: Copy>(symbol: &[u8]) -> T {
    unsafe { crate::extension::probe("builtin", symbol).unwrap() }
}

fn text(words: &[u32]) -> String {
    // SAFETY: The signature of the DLL's export.
    unsafe { builtin::<fn(&[u32]) -> String>(b"repl_event_list_text")(words) }
}

fn folded(events: &[Event]) -> String {
    // SAFETY: The signature of the DLL's export.
    unsafe { builtin::<fn(&[Event]) -> String>(b"repl_event_list_folded")(events) }
}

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
        folded(&[cc(1, 64), cc(1, 127), cc(1, 0)]),
        "Modulation ×3 (min:0, max:127)"
    );
    assert_eq!(
        folded(&[cc(1, 0), cc(7, 100), cc(1, 3)]),
        "Modulation, Volume ×3"
    );
    // A switch is on or off, not a number.
    assert_eq!(
        folded(&[event(&[0x20B0_4040]), event(&[0x20B0_4000])]),
        "Sustain ×2"
    );
}
