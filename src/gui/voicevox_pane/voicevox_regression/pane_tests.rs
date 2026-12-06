//! The singer pane in a headless `Editor::dock`, with a fixed `/singers` list and no engine:
//! a click names the singer in the caret's cell, undo takes it back, and the chosen
//! labels follow the caret's cell.
use crate::gui::dock::harness::{Harness, DEFAULT};
use crate::{
    extension::{MASCOT, VOICEVOX},
    gui::mascot_playback::Playback,
    voicevox::voices,
};
use eframe::egui::{Event, Key, Modifiers, PointerButton, Shape};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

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
    voices::hold(voicevox_voices::voices(SINGERS).unwrap());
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

/// Answers the mascot server's PSD list and reports each requested character.
fn mascot_server(psd_file_names: &'static str) -> (std::net::SocketAddr, mpsc::Receiver<String>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(&mut stream);
            let (mut request, mut line, mut length) = (String::new(), String::new(), 0);
            reader.read_line(&mut request).unwrap();
            while reader.read_line(&mut line).unwrap() > 2 {
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let answer = match request.trim_end() {
                "GET /psd-filenames HTTP/1.1" => psd_file_names,
                "POST /change-character HTTP/1.1" => {
                    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let _ = send.send(body["character_name"].as_str().unwrap().to_owned());
                    "ok"
                }
                other => panic!("unexpected request {other:?}"),
            };
            write!(
                stream,
                "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

{answer}",
                answer.len()
            )
            .unwrap();
        }
    });
    (address, receive)
}

#[test]
fn choosing_another_character_shows_it_as_the_mascot_or_zundamon_without_a_psd() {
    voices::hold(voicevox_voices::voices(SINGERS).unwrap());
    let (address, requested) = mascot_server(r#"["ずんだもん立ち絵素材2.3.psd","四国めたん.psd"]"#);
    let mut harness = Harness::with_extensions(&[VOICEVOX.to_owned(), MASCOT.to_owned()]);
    harness.editor.mascot_playback = Playback::at(address);
    // The look follows the singer only while the mascot pane is open.
    harness
        .editor
        .layout
        .open_extension(MASCOT, "mascot", false);
    harness.editor.startup.update(true, false);
    harness.editor.code = code(METAN);
    caret_at(&mut harness, METAN);
    let next = || requested.recv_timeout(Duration::from_secs(5)).unwrap();

    click(&mut harness, "春日部つむぎ");
    assert_eq!(next(), "ずんだもん");
    click(&mut harness, "四国めたん");
    assert_eq!(next(), "四国めたん");
    // A style of the same character, and a move between two singers without a PSD,
    // leave the look as it is.
    click(&mut harness, "あまあま");
    click(&mut harness, "春日部つむぎ");
    assert_eq!(next(), "ずんだもん");
    caret_at(&mut harness, ZUNDAMON);
    click(&mut harness, "春日部つむぎ");
    assert!(requested.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn the_singers_the_mascot_server_has_a_psd_of_are_listed_first() {
    voices::hold(voicevox_voices::voices(SINGERS).unwrap());
    let (address, _requested) = mascot_server(r#"["春日部つむぎ.psd"]"#);
    let mut harness = Harness::with_extensions(&[VOICEVOX.to_owned()]);
    harness.editor.mascot_playback = Playback::at(address);
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    let top = |harness: &Harness, label| harness.text_rects(label)[0].top();
    // The PSD list arrives from another thread.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while top(&harness, "春日部つむぎ") > top(&harness, "ずんだもん") {
        assert!(
            std::time::Instant::now() < deadline,
            "the order did not change"
        );
        std::thread::sleep(Duration::from_millis(20));
        harness.settle(DEFAULT);
    }
}
