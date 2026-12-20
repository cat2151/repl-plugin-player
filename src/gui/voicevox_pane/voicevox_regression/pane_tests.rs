//! The singer pane in a headless `Editor::dock`, with a fixed `/singers` list and no engine:
//! a click names the singer in the caret's cell, undo takes it back, and the chosen
//! labels follow the caret's cell. The mascot's looks are checked through the builtin DLL's
//! probes, which take the mascot server's address instead of the DLL's statics that other
//! tests' panes also use.
use super::mascot_server;
use crate::execution::{Scope, request};
use crate::extension::{VOICEVOX, tests::context};
use crate::gui::dock::harness::{DEFAULT, Harness};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Shape};
use repl_extension_api::voicevox::Edit;
use std::net::SocketAddr;
use std::time::Duration;
use voicevox_voices::Voice;

/// The builtin DLL's `symbol`.
///
/// # Safety
/// `T` must be the signature the DLL exports `symbol` with.
unsafe fn builtin<T: Copy>(symbol: &[u8]) -> T {
    unsafe { crate::extension::probe("builtin", symbol).unwrap() }
}

/// Holds [`SINGERS`] as the pane's list.
fn hold() -> Vec<Voice> {
    let voices = voicevox_voices::voices(SINGERS).unwrap();
    // SAFETY: The signature of the DLL's export.
    let hold = unsafe { builtin::<fn(Vec<Voice>)>(b"repl_voicevox_hold") };
    hold(voices.clone());
    voices
}

const SINGERS: &str = r#"[
    {"name":"ずんだもん","speaker_uuid":"z","styles":[
        {"name":"ノーマル","id":3003,"type":"frame_decode"},
        {"name":"あまあま","id":3001,"type":"frame_decode"}]},
    {"name":"四国めたん","speaker_uuid":"m","styles":[
        {"name":"ノーマル","id":3002,"type":"frame_decode"},
        {"name":"あまあま","id":3000,"type":"frame_decode"}]},
    {"name":"春日部つむぎ","speaker_uuid":"t","styles":[
        {"name":"ノーマル","id":3008,"type":"frame_decode"}]}]"#;

const METAN: &str = "play('a', {character: '四国めたん', style: 'ノーマル'});\n";
const ZUNDAMON: &str = "play('b', {style: 'あまあま', character: 'ずんだもん'});\n";
const UNNAMED: &str = "play('c');\n";

fn code(metan: &str) -> String {
    format!("// %% a\n{metan}// %% b\n{ZUNDAMON}// %% c\n{UNNAMED}")
}

/// Puts the caret at the start of `line` and lets the pane read its cell.
fn caret_at(harness: &mut Harness, line: &str) {
    let code = &harness.editor.code;
    let at = code[..code.find(line).unwrap()].chars().count();
    harness.editor.script_editor.put_caret(at);
    harness.settle(DEFAULT);
}

fn click(harness: &mut Harness, label: &str) {
    harness.click_text(label, PointerButton::Primary).unwrap();
    // A label under the pointer is drawn hovered, not as it is chosen.
    harness.frame(DEFAULT, vec![Event::PointerGone]);
    harness.settle(DEFAULT);
}

/// The pane's labels drawn on the selection color.
fn chosen(harness: &Harness) -> Vec<String> {
    let fill = harness.ctx.global_style().visuals.selection.bg_fill;
    let filled: Vec<_> = harness
        .shapes()
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect();
    let mut labels = vec![];
    for label in [
        "ずんだもん",
        "四国めたん",
        "春日部つむぎ",
        "ノーマル",
        "あまあま",
    ] {
        for drawn in harness.text_rects(label) {
            if filled.iter().any(|rect| rect.contains(drawn.center())) {
                labels.push(label.to_owned());
            }
        }
    }
    labels
}

#[test]
fn a_click_names_the_singer_in_the_caret_cell_and_the_chosen_labels_follow_the_caret() {
    hold();
    // The pane's looks are asked of a stand-in, so no running mascot server changes its look.
    let (address, _requested) = mascot_server("[]").unwrap();
    // SAFETY: The signature of the DLL's export.
    let looks_at = unsafe { builtin::<fn(SocketAddr)>(b"repl_voicevox_looks_at") };
    looks_at(address);
    let mut harness = Harness::with_extensions(&[VOICEVOX.to_owned()]);
    // Without a host the editor waits for one and does not hold the focus.
    harness.editor.startup.update(true, false);
    harness.editor.code = code(METAN);
    caret_at(&mut harness, METAN);
    assert_eq!(chosen(&harness), ["四国めたん", "ノーマル"]);

    // A style keeps the character; a character takes its first style.
    click(&mut harness, "あまあま");
    let sweet = METAN.replace("'ノーマル'", "'あまあま'");
    assert_eq!(harness.editor.code, code(&sweet));
    assert_eq!(chosen(&harness), ["四国めたん", "あまあま"]);
    click(&mut harness, "春日部つむぎ");
    let tsumugi = METAN.replace("四国めたん", "春日部つむぎ");
    assert_eq!(harness.editor.code, code(&tsumugi));
    assert_eq!(chosen(&harness), ["春日部つむぎ", "ノーマル"]);

    // Each click is one undo step of the editor.
    let undo = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::COMMAND,
    };
    harness.frame(DEFAULT, vec![undo]);
    harness.settle(DEFAULT);
    assert_eq!(harness.editor.code, code(&sweet));

    caret_at(&mut harness, ZUNDAMON);
    assert_eq!(chosen(&harness), ["ずんだもん", "あまあま"]);

    // A cell that names no singer is left as it is.
    caret_at(&mut harness, UNNAMED);
    assert!(chosen(&harness).is_empty());
    click(&mut harness, "四国めたん");
    assert_eq!(harness.editor.code, code(&sweet));
}

#[test]
fn opening_the_pane_again_keeps_the_one_pane() {
    let mut harness = Harness::with_extensions(&[VOICEVOX.to_owned()]);
    for input in [false, true, false] {
        harness
            .editor
            .layout
            .open_extension(VOICEVOX, "voicevox", input);
        assert_eq!(super::panes(&harness), 1);
    }
}

#[test]
fn choosing_another_character_shows_it_as_the_mascot_or_zundamon_without_a_psd() {
    let voices = hold();
    let (address, requested) =
        mascot_server(r#"["ずんだもん立ち絵素材2.3.psd","四国めたん.psd"]"#).unwrap();
    // SAFETY: The signature of the DLL's export.
    let click_probe = unsafe {
        builtin::<fn(SocketAddr, bool, &[Voice], &str, usize, u32) -> Option<Edit>>(
            b"repl_voicevox_click_probe",
        )
    };
    let style = |character: &str, style: Option<&str>| {
        let voice = voices.iter().find(|voice| {
            voice.name == character && style.is_none_or(|style| voice.style_name == style)
        });
        voice.unwrap().style_id
    };
    let mut cell = request(&code(METAN), 0, 0, Scope::Cell).code;
    assert_eq!(cell, METAN);
    // A character's label hands over its first style; the look follows the singer while
    // the mascot pane is in the layout.
    let click = |cell: &mut String, style_id| {
        let edit = click_probe(address, true, &voices, cell, 0, style_id).unwrap();
        *cell = edit.cell;
    };
    let next = || requested.recv_timeout(Duration::from_secs(5)).unwrap();

    click(&mut cell, style("春日部つむぎ", None));
    assert_eq!(next(), "ずんだもん");
    click(&mut cell, style("四国めたん", None));
    assert_eq!(next(), "四国めたん");
    // A style of the same character, and a move between two singers without a PSD,
    // leave the look as it is.
    click(&mut cell, style("四国めたん", Some("あまあま")));
    click(&mut cell, style("春日部つむぎ", None));
    assert_eq!(next(), "ずんだもん");
    let mut zundamon = ZUNDAMON.to_owned();
    click(&mut zundamon, style("春日部つむぎ", None));
    assert!(requested.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn the_singers_the_mascot_server_has_a_psd_of_are_listed_first() {
    let voices = voicevox_voices::voices(SINGERS).unwrap();
    let (address, _requested) = mascot_server(r#"["春日部つむぎ.psd"]"#).unwrap();
    // SAFETY: The signatures of the DLL's exports.
    let (with_look, draw) = unsafe {
        (
            builtin::<fn(SocketAddr, &[Voice]) -> Result<Vec<String>, String>>(
                b"repl_voicevox_with_look",
            ),
            builtin::<
                fn(
                    &mut egui::Ui,
                    Option<Result<&[Voice], &str>>,
                    Option<&str>,
                    Option<&str>,
                    &[&str],
                ) -> Option<u32>,
            >(b"repl_voicevox_draw_probe"),
        )
    };
    let with_look = with_look(address, &voices).unwrap();
    assert_eq!(with_look, ["春日部つむぎ"]);
    let with_look: Vec<&str> = with_look.iter().map(String::as_str).collect();
    let ctx = context();
    crate::i18n::fonts(&ctx);
    let shapes = crate::extension::tests::frame(&ctx, 0.0, vec![], |ui| {
        draw(ui, Some(Ok(&voices)), None, None, &with_look);
    });
    let top = |label: &str| {
        shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == label => Some(text.pos.y),
                _ => None,
            })
            .unwrap()
    };
    assert!(top("春日部つむぎ") < top("ずんだもん"));
}

#[test]
fn a_singer_without_a_psd_shows_the_fallback() {
    // SAFETY: The signature of the DLL's export.
    let look = unsafe { builtin::<fn(&[String], &str) -> String>(b"repl_voicevox_look") };
    let names = [
        "ずんだもん立ち絵素材2.3.psd".to_owned(),
        "四国めたん.psd".to_owned(),
    ];
    assert_eq!(look(&names, "四国めたん"), "四国めたん");
    assert_eq!(look(&names, "春日部つむぎ"), "ずんだもん");
    assert_eq!(look(&[], "四国めたん"), "ずんだもん");
}
