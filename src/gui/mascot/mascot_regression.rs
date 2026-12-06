//! Real UAPMD transport and headless Editor::dock with a local HTTP receiver.
use crate::gui::dock::harness::{Harness, DEFAULT};
use crate::{
    control::Control,
    e2e_script::Script,
    extension::{MASCOT, SIGNAL_GRAPH},
};
use mascot_render_protocol::PlaybackRequest;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const BEATS_PER_SECOND: f64 = 2.5;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::with_extensions(&[MASCOT.to_owned(), SIGNAL_GRAPH.to_owned()]);
    harness.editor.control = Some(app);
    let wav = fixture_path();
    let result = write_vocal_fixture(&wav).and_then(|()| check(&mut harness, script, &wav));
    (harness.editor.control.take().unwrap(), result)
}

fn fixture_path() -> PathBuf {
    let temporary = std::env::temp_dir().join(format!("rpp-mascot-pane-{}", std::process::id()));
    temporary
        .join("generated-voicevox")
        .join("a".repeat(64))
        .join("VOICEVOX.wav")
}

pub(crate) fn cleanup_fixture() -> io::Result<()> {
    let wav = fixture_path();
    for file in [&wav, &wav.with_extension("singing.json")] {
        if let Err(error) = std::fs::remove_file(file) {
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error);
            }
        }
    }
    for directory in wav.ancestors().skip(1).take(3) {
        if let Err(error) = std::fs::remove_dir(directory) {
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error);
            }
        }
    }
    Ok(())
}

fn write_vocal_fixture(path: &Path) -> Result<(), String> {
    let rate = 48000;
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| error.to_string())?;
    let mut wav = hound::WavWriter::create(path, spec).map_err(|error| error.to_string())?;
    for frame in 0..rate {
        let sample = if frame >= rate / 2 {
            0_i16
        } else if frame % 480 < 240 {
            1000
        } else {
            -1000
        };
        for _ in 0..2 {
            wav.write_sample(sample)
                .map_err(|error| error.to_string())?;
        }
    }
    wav.finalize().map_err(|error| error.to_string())?;
    std::fs::write(
        path.with_extension("singing.json"),
        r#"{"character":"四国めたん","intervals":[[0.0,0.5]]}"#,
    )
    .map_err(|error| error.to_string())
}

fn check(harness: &mut Harness, script: &Script, wav: &Path) -> Result<(), String> {
    let message = |error: io::Error| error.to_string();
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(message)?;
    listener.set_nonblocking(true).map_err(message)?;
    // SAFETY: The builtin DLL exports this probe with this signature.
    let send_to =
        unsafe { crate::extension::probe::<fn(SocketAddr)>("builtin", b"repl_mascot_send_to") }?;
    send_to(listener.local_addr().map_err(message)?);
    crate::gui::dock::e2e_engine::call(
        harness,
        script,
        "vocal clip",
        &serde_json::json!({"filepath":wav}),
    )?;

    check_silent_while_closed(harness, &listener)?;
    check_input_singer(harness, None)?;
    harness
        .editor
        .layout
        .open_extension(MASCOT, "mascot", false);
    harness.frame(DEFAULT, vec![]);
    let opened = receive(&listener)?;
    if opened.playing {
        return Err(format!("first request after opening the pane: {opened:?}"));
    }
    let start = operation(harness, script, &listener, "start", |playing, beat| {
        playing && (0.0..1.0).contains(&beat)
    })?;
    let seek = operation(harness, script, &listener, "seek", |playing, beat| {
        playing && (5.0..5.8).contains(&beat)
    })?;
    check_input_singer(harness, Some("四国めたん"))?;
    let rest = operation(harness, script, &listener, "rest", |playing, beat| {
        playing && (6.625..7.3).contains(&beat)
    })?;
    let muted = operation(
        harness,
        script,
        &listener,
        "muted vocal",
        |playing, beat| playing && (5.0..5.8).contains(&beat),
    )?;
    let loop_upper = operation(harness, script, &listener, "loop", |playing, beat| {
        playing && (6.875..7.5).contains(&beat)
    })?;
    let loop_lower = wait_for(harness, &listener, |playing, beat| {
        playing && (5.0..5.95).contains(&beat)
    })?;
    let stop = operation(harness, script, &listener, "stop", |playing, _| !playing)?;
    if !seek.singing
        || !loop_lower.singing
        || [&start, &rest, &muted, &loop_upper, &stop]
            .iter()
            .any(|r| r.singing)
    {
        return Err(format!(
            "unexpected singing flag: seek={seek:?}, rest={rest:?}, muted={muted:?}, beforeWrap={loop_upper:?}, afterWrap={loop_lower:?}, stop={stop:?}"
        ));
    }
    let exit = check_exit(harness, script, &listener)?;
    crate::gui::dock::e2e_engine::control(harness)?.log.event(
        "mascot_playback_verified",
        serde_json::json!({"start": start, "seek": seek, "rest": rest, "muted":muted, "beforeWrap": loop_upper,
            "afterWrap": loop_lower, "stop": stop, "exit": exit}),
    )
}

/// The app exits while playing: the mascot server gets a stop, and nothing after it from
/// the frames that close the app.
fn check_exit(
    harness: &mut Harness,
    script: &Script,
    listener: &TcpListener,
) -> Result<PlaybackRequest, String> {
    operation(harness, script, listener, "start", |playing, _| playing)?;
    harness.editor.extensions.exit();
    let exit = receive(listener)?;
    if exit.playing {
        return Err(format!("request on exit: {exit:?}"));
    }
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        harness.editor.update_extensions(true, None);
        std::thread::sleep(Duration::from_millis(20));
    }
    match listener.accept() {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(exit),
        Err(error) => Err(error.to_string()),
        Ok(_) => Err("the mascot server was contacted after the app exited".into()),
    }
}

/// With the extension on and its pane closed, the mascot server gets nothing.
fn check_silent_while_closed(harness: &mut Harness, listener: &TcpListener) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        std::thread::sleep(Duration::from_millis(20));
    }
    match listener.accept() {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
        Err(error) => Err(error.to_string()),
        Ok(_) => Err("the mascot server was contacted while its pane was closed".into()),
    }
}

fn check_input_singer(harness: &Harness, expected: Option<&str>) -> Result<(), String> {
    let graph = harness
        .editor
        .signal_graph
        .as_ref()
        .ok_or("Signal Flow missing")?;
    let track = graph
        .tracks
        .iter()
        .find(|track| track.index == 1)
        .ok_or("Vocal track missing")?;
    // SAFETY: The builtin DLL exports this probe with this signature.
    let input_singers = unsafe {
        crate::extension::probe::<fn() -> HashMap<String, String>>(
            "builtin",
            b"repl_mascot_input_singers",
        )
    }?;
    let input_singers = input_singers();
    let found = input_singers.get(&track.id).map(String::as_str);
    if found == expected {
        Ok(())
    } else {
        Err(format!(
            "Signal Flow vocal input singer: {found:?}, expected {expected:?}"
        ))
    }
}

fn operation(
    harness: &mut Harness,
    script: &Script,
    listener: &TcpListener,
    title: &str,
    accept: impl Fn(bool, f64) -> bool,
) -> Result<PlaybackRequest, String> {
    crate::gui::dock::e2e_engine::control(harness)?.run(script.cell(title)?)?;
    wait_for(harness, listener, accept).map_err(|error| format!("{title}: {error}"))
}

fn wait_for(
    harness: &mut Harness,
    listener: &TcpListener,
    accept: impl Fn(bool, f64) -> bool,
) -> Result<PlaybackRequest, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut seen = None;
    while Instant::now() < deadline {
        harness.editor.refresh_timeline();
        let snapshot = harness
            .editor
            .timeline
            .as_ref()
            .ok_or_else(|| harness.editor.timeline_error.clone())?;
        let state = &snapshot.light["state"];
        let playing = state["isPlaying"].as_bool().ok_or("missing isPlaying")?;
        let sample = state["playheadSamples"]
            .as_f64()
            .ok_or("missing playheadSamples")?;
        let rate = snapshot.light["sampleRate"]
            .as_f64()
            .ok_or("missing sampleRate")?;
        let beat = sample / rate * BEATS_PER_SECOND;
        seen = Some((playing, beat));
        if playing || accept(playing, beat) {
            harness.frame(DEFAULT, vec![]);
            let request = receive(listener)?;
            if request.playing != playing
                || request
                    .beat
                    .is_none_or(|actual| (actual - beat).abs() > 0.001)
                || (request.beats_per_second - BEATS_PER_SECOND).abs() > 0.001
            {
                return Err(format!(
                    "snapshot playing={playing}, beat={beat}, request={request:?}"
                ));
            }
            if accept(playing, beat) {
                return Ok(request);
            }
        }
        std::thread::sleep(SAMPLE_INTERVAL);
    }
    Err(format!(
        "transport did not reach expected state; last observed {seen:?}"
    ))
}

fn receive(listener: &TcpListener) -> Result<PlaybackRequest, String> {
    receive_http(listener).map_err(|error| format!("receive /playback: {error}"))
}

fn receive_http(listener: &TcpListener) -> io::Result<PlaybackRequest> {
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(error) => return Err(error),
        }
    };
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if line.trim_end() != "POST /playback HTTP/1.1" {
        return Err(io::Error::other(format!(
            "unexpected request line {line:?}"
        )));
    }
    let mut length = None;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::Error::other("incomplete request headers"));
        }
        if line.trim_end().is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = value.trim_end().parse::<usize>().ok();
        }
    }
    let mut body = vec![
        0;
        length
            .filter(|n| *n < 1024)
            .ok_or_else(|| io::Error::other("invalid Content-Length"))?
    ];
    reader.read_exact(&mut body)?;
    let request = serde_json::from_slice(&body)?;
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    Ok(request)
}
