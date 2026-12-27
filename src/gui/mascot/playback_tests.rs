//! The builtin DLL's mascot playback, through the probes it exports.
use crate::extension::probe;
use crate::gui::tracks::{tracks, transport};
use eframe::egui::{self, Color32, Rect};
use mascot_render_protocol::pane_frame::PaneFrame;
use repl_extension_api::tracks::Tracks;
use serde_json::json;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use timeline_view::projection::project;

type EnsureStarted<'a> = dyn FnMut(&mut dyn FnMut() -> bool, &mut dyn FnMut() -> io::Result<Child>) -> io::Result<()>
    + 'a;

/// The builtin DLL's `symbol`.
///
/// # Safety
/// `T` must be the signature the DLL exports `symbol` with.
unsafe fn builtin<T: Copy>(symbol: &[u8]) -> T {
    unsafe { probe("builtin", symbol).unwrap() }
}

#[test]
fn input_singer_requires_a_single_voice_in_the_relevant_clips() {
    // SAFETY: The signature of the DLL's export.
    let input_singers = unsafe {
        builtin::<fn(&Tracks, &[(PathBuf, String)]) -> HashMap<String, String>>(
            b"repl_mascot_input_singers_of",
        )
    };
    let first = "X:/generated-voicevox/a/VOICEVOX.wav";
    let second = "X:/generated-voicevox/b/VOICEVOX.wav";
    let singers = [
        (PathBuf::from(first), "ずんだもん".to_owned()),
        (PathBuf::from(second), "四国めたん".to_owned()),
    ];
    let mut data = json!({
        "sampleRate":48000, "state":{"tempo":120, "isPlaying":true,"playheadSamples":24000},
        "tracks":[{"trackIndex":0,"clips":[
            {"clipType":"audio","filepath":first,"positionSamples":0,"durationSamples":48000},
            {"clipType":"audio","filepath":second,"positionSamples":48000,"durationSamples":48000}
        ]}],
        "view":{"tracks":[{"trackId":"vocals","clips":[]}]}
    });
    let selected = |data: &serde_json::Value| {
        let view = project(data);
        let tracks = tracks(&view, &HashMap::new());
        let clicks = std::cell::Cell::default();
        let read = transport(&view, Instant::now(), &tracks, &[], &clicks);
        input_singers(&read, &singers).remove("vocals")
    };
    assert_eq!(selected(&data).as_deref(), Some("ずんだもん"));
    data["state"]["playheadSamples"] = json!(48000);
    assert_eq!(selected(&data).as_deref(), Some("四国めたん"));
    data["state"]["isPlaying"] = json!(false);
    assert_eq!(selected(&data), None);
    data["tracks"][0]["clips"][0]["muted"] = json!(true);
    assert_eq!(selected(&data).as_deref(), Some("四国めたん"));
    data["tracks"][0]["clips"][1]["filepath"] = json!("X:/recording.wav");
    assert_eq!(selected(&data), None);
}

#[test]
fn reads_only_the_saved_mascot_flag() {
    // SAFETY: The signature of the DLL's export.
    let reads = unsafe { builtin::<fn(&str) -> io::Result<bool>>(b"repl_mascot_reads_enabled") };
    for (json, expected) in [
        (
            r#"{"mascot_enabled":true,"voicevox_engine":"X:/voicevox/run.exe"}"#,
            true,
        ),
        (r#"{"mascot_enabled":false}"#, false),
        (r#"{"session":null}"#, false),
    ] {
        assert_eq!(reads(json).unwrap(), expected);
    }
}

#[test]
fn searches_in_the_same_order_as_cat_smf_editor() {
    // SAFETY: The signature of the DLL's export.
    let candidates = unsafe {
        builtin::<fn(&Path, Option<&OsStr>) -> Vec<PathBuf>>(b"repl_mascot_server_candidates")
    };
    assert_eq!(
        candidates(
            Path::new("X:/projects/repl-plugin-player/target/release/repl-plugin-player.exe"),
            Some(OsStr::new("X:/tools")),
        ),
        [
            PathBuf::from("X:/projects/repl-plugin-player/target/release/mascot-render-server.exe"),
            PathBuf::from(
                "X:/projects/mascot-render-server/target/release/mascot-render-server.exe"
            ),
            PathBuf::from("X:/tools/mascot-render-server.exe"),
        ]
    );
}

#[test]
fn reuses_an_external_server_and_throttles_failed_launches() {
    // SAFETY: The signature of the DLL's export.
    let server =
        unsafe { builtin::<fn(&mut dyn FnMut(&mut EnsureStarted))>(b"repl_mascot_server_probe") };
    server(&mut |ensure_started| {
        ensure_started(&mut || true, &mut || {
            panic!("external server is already ready")
        })
        .unwrap();
        assert!(
            ensure_started(&mut || false, &mut || Err(io::ErrorKind::NotFound.into())).is_err()
        );
        ensure_started(&mut || false, &mut || panic!("startup should be throttled")).unwrap();
    });
}

/// The server the playback started ends with it.
#[test]
fn the_started_server_ends_with_its_owner() {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::WAIT_OBJECT_0,
        System::Threading::{OpenProcess, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject},
    };
    // SAFETY: The signature of the DLL's export.
    let server =
        unsafe { builtin::<fn(&mut dyn FnMut(&mut EnsureStarted))>(b"repl_mascot_server_probe") };
    let mut process = None;
    server(&mut |ensure_started| {
        ensure_started(&mut || false, &mut || {
            let child = Command::new("ping")
                .args(["-n", "60", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            // SAFETY: Opens a handle to the child just started; null when it fails.
            let handle = unsafe { OpenProcess(SYNCHRONIZATION_SYNCHRONIZE, 0, child.id()) };
            assert!(!handle.is_null());
            // SAFETY: A non-null handle owned here.
            process = Some(unsafe { OwnedHandle::from_raw_handle(handle) });
            Ok(child)
        })
        .unwrap();
    });
    let process = process.expect("the server was launched");
    // SAFETY: A valid process handle; waits not at all.
    let ended = unsafe { WaitForSingleObject(process.as_raw_handle(), 0) };
    assert_eq!(ended, WAIT_OBJECT_0);
}

#[test]
fn portrait_matches_the_displayed_psd_and_crops_the_top_thirty_percent() {
    // SAFETY: The signature of the DLL's export.
    let portrait = unsafe {
        builtin::<fn(&egui::Ui, PaneFrame, egui::TextureHandle, &str, Rect) -> bool>(
            b"repl_mascot_portrait_probe",
        )
    };
    let ctx = egui::Context::default();
    let texture = ctx.load_texture(
        "portrait",
        egui::ColorImage::filled([100, 200], Color32::BLUE),
        egui::TextureOptions::LINEAR,
    );
    let frame = || PaneFrame {
        writer_pid: 1,
        captured_at_unix_ms: 0,
        png_path: "X:/cache/pose.png".into(),
        psd_path_in_zip: "素材/四国めたん立ち絵.psd".into(),
        view_rect: [0.0, 0.0, 100.0, 200.0],
        image_rect: [0.0, 0.0, 100.0, 200.0],
        portrait_uv: [0.0, 0.0, 1.0, 0.30],
        bend_offset_x: None,
    };
    let bounds = Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(124.0, 42.0));
    let mut matches = vec![];
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        for character in ["ずんだもん", "四国めたん"] {
            matches.push(portrait(ui, frame(), texture.clone(), character, bounds));
        }
    });
    assert_eq!(matches, [false, true]);
    let meshes: Vec<_> = (output.shapes.iter())
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => Some(mesh),
            _ => None,
        })
        .collect();
    assert_eq!(meshes.len(), 1);
    let mesh = meshes[0];
    assert!(
        mesh.vertices
            .iter()
            .all(|vertex| (0.0..=0.30).contains(&vertex.uv.y))
    );
    assert!(mesh.vertices.iter().any(|vertex| vertex.uv.y == 0.30));
    let rect = mesh.calc_bounds();
    assert!(bounds.contains_rect(rect));
    assert!((rect.width() / rect.height() - 100.0 / 60.0).abs() < 0.001);
    output.drop_without_applying_deltas();
}
