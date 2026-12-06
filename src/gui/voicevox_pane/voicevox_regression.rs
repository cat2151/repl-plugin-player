//! Real UAPMD and VOICEVOX engine with a headless `Editor::dock` showing the singer pane:
//! the pane stays one, a phrase is sung by the singer its text names and brings the
//! Timeline tab to the front with the phrase drawn in it, `replace` leaves only the new
//! phrase where phrases overlap, one that names none is an error, and a click in the pane
//! sings the caret's cell again in the clicked voice.
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{
    control::Control,
    e2e_script::Script,
    extension::{MASCOT, VOICEVOX},
    snippets::Library,
};
use eframe::egui;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use voicevox_voices::Voice;

const CHARACTER: &str = "四国めたん";
const STYLE: &str = "ノーマル";

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    crate::script_ui::enable(true);
    let mut harness = Harness::with_extensions(&[VOICEVOX.to_owned()]);
    harness.editor.control = Some(app);
    let engine = crate::voicevox::engine().and_then(|engine| {
        crate::voicevox::version(&crate::voicevox::agent(Duration::from_secs(5)), &engine)
    });
    let result = match engine {
        Err(error) => control(&mut harness).and_then(|app| {
            app.log
                .event("voicevox_voice_pane_skipped", json!({"reason": error}))
        }),
        Ok(_) => check(&mut harness, script),
    };
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    open_pane(harness)?;
    let list = singers(harness)?;
    let named = |character: &str| {
        list.iter()
            .find(|voice| voice.name == character && voice.style_name == STYLE)
            .map(|voice| voice.style_id)
            .ok_or(format!("{character} / {STYLE} is not a VOICEVOX singer"))
    };
    let named = named(CHARACTER)?;
    harness.editor.layout = file::read(HIDDEN_TIMELINE, &[VOICEVOX.to_owned()])?;
    harness.settle(DEFAULT);
    if drawn(harness, &Pane::Timeline).is_some() {
        return Err("the Timeline tab is in front before the phrase asks for it".into());
    }

    let track = call(harness, script, "tracks", &Value::Null)?
        .as_u64()
        .ok_or("tracks")?
        + 1;
    let metan = sing(
        harness,
        script,
        json!({"track": track, "character": CHARACTER, "style": STYLE}),
    )?;
    if metan["tracks"] != json!(track + 1) || metan["clips"].as_array().map(Vec::len) != Some(1) {
        return Err(format!(
            "track {track} was not added for the phrase: {metan}"
        ));
    }
    let timeline = timeline_shown(harness)?;
    let zundamon = sing(
        harness,
        script,
        json!({"track": track, "character": voicevox_voices::DEFAULT_CHARACTER, "style": STYLE}),
    )?;
    let clips: Vec<&str> = zundamon["clips"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let [first, second] = clips[..] else {
        return Err(format!(
            "{} sang the same WAV as {CHARACTER}: {zundamon}",
            voicevox_voices::DEFAULT_CHARACTER
        ));
    };
    if metan["clips"][0].as_str() != Some(first) || first == second {
        return Err(format!(
            "expected {CHARACTER} then {}: {zundamon}",
            voicevox_voices::DEFAULT_CHARACTER
        ));
    }
    let replaced = sing(
        harness,
        script,
        json!({"track": track, "character": CHARACTER, "style": STYLE, "replace": true}),
    )?;
    if replaced["clips"] != json!([first]) {
        return Err(format!(
            "replace did not leave {CHARACTER} alone on the track: {replaced}"
        ));
    }

    let clicked = clicked(harness, script, track, second)?;

    let unnamed = refused(harness, script, json!({"track": track}))?;
    if !unnamed.contains(CHARACTER) || !unnamed.contains(voicevox_voices::DEFAULT_CHARACTER) {
        return Err(format!("the error does not list the characters: {unnamed}"));
    }
    control(harness)?.log.event(
        "voicevox_voice_pane_verified",
        json!({"styleId": named, "track": track, "clips": clips, "replaced": replaced["clips"],
            "unnamed": unnamed, "clicked": clicked,
            "timeline": {"waveforms": timeline.waveforms, "pitchLines": timeline.pitch_lines}}),
    )
}

/// The track's clips once a click on zundamon in the pane has sung the editor's `pane` cell
/// again, which names the other singer, over the phrase `track` holds alone; and the look
/// a stand-in mascot server was asked to show, with the mascot pane in the layout.
fn clicked(
    harness: &mut Harness,
    script: &Script,
    track: u64,
    expected: &str,
) -> Result<Value, String> {
    let (mascot, looks) = mascot_server(r#"["ずんだもん.psd","四国めたん.psd"]"#)
        .map_err(|error| format!("stand-in mascot server: {error}"))?;
    // SAFETY: The builtin DLL exports these probes with these signatures.
    let (send_to, looks_at) = unsafe {
        (
            crate::extension::probe::<fn(SocketAddr)>("builtin", b"repl_mascot_send_to")?,
            crate::extension::probe::<fn(SocketAddr)>("builtin", b"repl_voicevox_looks_at")?,
        )
    };
    // Before the mascot pane is in the layout, so no mascot server is started.
    send_to(mascot);
    looks_at(mascot);
    // The caret stays at the start, where the editor that was never typed in left it.
    harness.editor.code = script.cell("pane")?.to_owned();
    harness.editor.layout = file::read(HIDDEN_TIMELINE, &[VOICEVOX.to_owned()])?;
    harness
        .editor
        .layout
        .open_extension(MASCOT, "mascot", false);
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    let zundamon = voicevox_voices::DEFAULT_CHARACTER;
    harness.click_text(zundamon, egui::PointerButton::Primary)?;
    if !harness.editor.code.contains(zundamon) {
        return Err(format!("the click did not name {zundamon} in the cell"));
    }
    let look = looks
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| format!("the click did not show {zundamon} as the mascot"))?;
    if look != zundamon {
        return Err(format!("the click showed {look} as the mascot"));
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        listen(harness, 100)?;
        let sung = call(harness, script, "sung", &json!({"track": track}))?;
        if sung["clips"] == json!([expected]) {
            return Ok(
                json!({"clips": sung["clips"], "tracks": sung["tracks"], "mascotLook": look}),
            );
        }
        if Instant::now() > deadline {
            return Err(format!("the click did not sing the cell again: {sung}"));
        }
    }
}

/// Runs the built-in snippet that opens the pane twice; the layout then holds one pane.
fn open_pane(harness: &mut Harness) -> Result<(), String> {
    const SNIPPET: &str = "try-change-voicevox";
    let snippet = Library::default()
        .load()?
        .into_iter()
        .find(|snippet| snippet.group == "Built-in" && snippet.name == SNIPPET)
        .ok_or(format!("no built-in {SNIPPET}"))?;
    let request = crate::snippet_insert::insert(&mut String::new(), 0, &snippet);
    for _ in 0..2 {
        control(harness)?.run_request_result(&request)?;
        harness.settle(DEFAULT);
    }
    match panes(harness) {
        1 => Ok(()),
        count => Err(format!("{SNIPPET} twice left {count} {VOICEVOX} panes")),
    }
}

/// The VOICEVOX panes in the layout, docked or floating.
fn panes(harness: &Harness) -> usize {
    harness
        .editor
        .layout
        .extension_instances()
        .iter()
        .filter(|(view, _)| *view == VOICEVOX)
        .count()
}

/// Frames until the pane has the engine's singers.
fn singers(harness: &mut Harness) -> Result<Arc<[Voice]>, String> {
    type Listed = Option<Result<Arc<[Voice]>, String>>;
    // SAFETY: The builtin DLL exports this probe with this signature.
    let catalog =
        unsafe { crate::extension::probe::<fn() -> Listed>("builtin", b"repl_voicevox_catalog") }?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        harness.frame(DEFAULT, vec![]);
        if let Some(listed) = catalog() {
            return listed;
        }
        if Instant::now() > deadline {
            return Err("the VOICEVOX singers did not arrive".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The `sung` cell's value once the phrase is placed and playing.
fn sing(harness: &mut Harness, script: &Script, args: Value) -> Result<Value, String> {
    call(harness, script, "sing", &args)?;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        listen(harness, 100)?;
        let value = call(harness, script, "sung", &args)?;
        if !value.is_null() {
            return Ok(value);
        }
        if Instant::now() > deadline {
            return Err(format!("the phrase was not sung: {args}"));
        }
    }
}

/// The console error a phrase's singing task stops with.
fn refused(harness: &mut Harness, script: &Script, args: Value) -> Result<String, String> {
    let before = control(harness)?.results.len();
    call(harness, script, "sing", &args)?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        listen(harness, 100)?;
        let results = &control(harness)?.results;
        if let Some(error) = results[before..].iter().find(|result| result.error) {
            return Ok(error.body.clone());
        }
        if Instant::now() > deadline {
            return Err(format!("the phrase was not refused: {args}"));
        }
    }
}

/// A layout like the user's: Timeline is in no tree, so reading it puts Timeline in the
/// tabs of Execution, behind the VOICEVOX pane in front.
pub(in crate::gui) const HIDDEN_TIMELINE: &str = r#"
[root]
row = [
  { width = 1, view = "editor" },
  { width = 1, tabs = [
    { view = "main" },
    { view = "timeline" },
    { view = "scope" },
    { view = "log" },
    { view = "reference" },
    { view = "console" },
    { active = true, view = "builtin/voicevox" },
  ] },
]
"#;

/// What the last frame drew of audio clips inside the tile of `pane`, or `None` while the
/// pane is not in front.
#[derive(Debug, Default, PartialEq)]
pub(in crate::gui) struct Drawn {
    /// Waveform meshes, in the timeline's audio clip color.
    pub waveforms: usize,
    /// Pitch lines over the waveforms.
    pub pitch_lines: usize,
}

pub(in crate::gui) fn drawn(harness: &Harness, pane: &Pane) -> Option<Drawn> {
    const AUDIO: egui::Color32 = egui::Color32::from_rgb(48, 170, 169);
    const PITCH: egui::Color32 = egui::Color32::from_rgb(255, 218, 122);
    fn count(shape: &egui::Shape, inside: egui::Rect, drawn: &mut Drawn) {
        match shape {
            egui::Shape::Mesh(mesh)
                if mesh.vertices.first().is_some_and(|v| v.color == AUDIO)
                    && inside.contains_rect(mesh.calc_bounds()) =>
            {
                drawn.waveforms += 1;
            }
            egui::Shape::Path(path)
                if path.stroke.color == egui::epaint::ColorMode::Solid(PITCH)
                    && inside.contains_rect(shape.visual_bounding_rect()) =>
            {
                drawn.pitch_lines += 1;
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| count(s, inside, drawn)),
            _ => {}
        }
    }
    let tree = &harness.editor.layout.tree;
    let tile = tree.tiles.find_pane(pane)?;
    if !tree.active_tiles().contains(&tile) {
        return None;
    }
    let inside = tree.tiles.rect(tile)?;
    let mut drawn = Drawn::default();
    for clipped in harness.shapes() {
        count(&clipped.shape, inside, &mut drawn);
    }
    Some(drawn)
}

/// Frames reading the timeline until the Timeline tab is in front with a waveform and its
/// pitch drawn in it.
fn timeline_shown(harness: &mut Harness) -> Result<Drawn, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        match drawn(harness, &Pane::Timeline) {
            Some(drawn) if drawn.waveforms > 0 && drawn.pitch_lines > 0 => return Ok(drawn),
            shown if Instant::now() > deadline => {
                return Err(format!(
                    "the Timeline tab does not show the phrase: {shown:?}"
                ));
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A stand-in mascot server: it answers its PSD list with `psd_file_names`, takes playback,
/// and reports each character it is asked to show.
pub(in crate::gui) fn mascot_server(
    psd_file_names: &'static str,
) -> std::io::Result<(SocketAddr, mpsc::Receiver<String>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let address = listener.local_addr()?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream, psd_file_names, &send);
        }
    });
    Ok((address, receive))
}

fn answer(
    mut stream: std::net::TcpStream,
    psd_file_names: &str,
    characters: &mpsc::Sender<String>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(&mut stream);
    let (mut request, mut line, mut length) = (String::new(), String::new(), 0);
    reader.read_line(&mut request)?;
    while reader.read_line(&mut line)? > 2 {
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = value.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let answer = match request.trim_end() {
        "GET /psd-filenames HTTP/1.1" => psd_file_names,
        "POST /change-character HTTP/1.1" => {
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            if let Some(name) = body["character_name"].as_str() {
                let _ = characters.send(name.to_owned());
            }
            "ok"
        }
        _ => "ok",
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    )
}

#[cfg(test)]
mod pane_tests;
