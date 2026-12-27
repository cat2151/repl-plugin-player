use super::tests::{Dir, catalog, effect};
use super::*;

pub(super) fn dexed_cartridge(dir: &Dir) -> PathBuf {
    let file = dir.file("Set/Bank.syx");
    let mut cartridge = vec![0u8; cmrt_core::dx7::DX7_BULK_DUMP_LEN];
    cartridge[..6].copy_from_slice(&[0xF0, 0x43, 0x00, 0x09, 0x20, 0x00]);
    *cartridge.last_mut().unwrap() = 0xF7;
    std::fs::write(&file, cartridge).unwrap();
    file
}

/// A CLAP plugin whose `clap.state` saves `TEMPLATE`.
mod saving {
    use clap_sys::{
        ext::state::{CLAP_EXT_STATE, clap_plugin_state},
        plugin::{clap_plugin, clap_plugin_descriptor},
        stream::{clap_istream, clap_ostream},
    };
    use std::ffi::{CStr, c_char, c_void};

    pub const TEMPLATE: [u8; 35 * 8] = [0; 35 * 8];

    unsafe extern "C" fn save(_: *const clap_plugin, stream: *const clap_ostream) -> bool {
        let stream = unsafe { &*stream };
        let written = unsafe { stream.write.unwrap()(stream, TEMPLATE.as_ptr().cast(), 280) };
        written == 280
    }
    unsafe extern "C" fn load(_: *const clap_plugin, _: *const clap_istream) -> bool {
        false
    }
    static STATE: clap_plugin_state = clap_plugin_state {
        save: Some(save),
        load: Some(load),
    };
    unsafe extern "C" fn extension(_: *const clap_plugin, id: *const c_char) -> *const c_void {
        if unsafe { CStr::from_ptr(id) } == CLAP_EXT_STATE {
            (&STATE as *const clap_plugin_state).cast()
        } else {
            std::ptr::null()
        }
    }

    pub fn plugin() -> clap_plugin {
        clap_plugin {
            desc: std::ptr::null::<clap_plugin_descriptor>(),
            plugin_data: std::ptr::null_mut(),
            init: None,
            destroy: None,
            activate: None,
            deactivate: None,
            start_processing: None,
            stop_processing: None,
            reset: None,
            process: None,
            get_extension: Some(extension),
            on_main_thread: None,
        }
    }
}

#[test]
fn a_new_instance_gives_the_template() {
    let dir = Dir::new("into-template");
    let shu = effect("audio.mikey.Shu", dir.file("Shu.clap"), "Ether");
    assert_eq!(into::check(&shu), Ok(()));
    let prepared = into::prepare(shu.clone()).unwrap();
    assert!(prepared.state.is_none(), "no template is kept yet");
    let plugin = saving::plugin();
    // SAFETY: the plugin above lives through the call, on this thread.
    let given =
        || {
            Ok(unsafe {
                clap::Plugin::given((&plugin as *const clap_sys::plugin::clap_plugin).cast())
            })
        };
    let made = into::into(given, prepared, true).unwrap().unwrap();
    assert_eq!(made.len(), saving::TEMPLATE.len());
    assert_ne!(made, saving::TEMPLATE);
    assert_eq!(built::kept("audio.mikey.Shu").unwrap(), saving::TEMPLATE);
    let again = into::prepare(shu).unwrap();
    assert_eq!(again.state, Some(made));
    let missing = effect("audio.mikey.Shu", dir.file("Shu.clap"), "Missing");
    assert!(into::check(&missing).is_err());
}

#[test]
fn a_patch_of_a_plugin_that_is_not_clap_is_refused() {
    let dir = Dir::new("into-vst3");
    let vst3 = vst3(&dir);
    let unknown = render("patch_state_02", &[("plugin", "id".into())]);
    assert_eq!(into::check(&vst3), Err(unknown.clone()));
    assert_eq!(into::prepare(vst3.clone()).err(), Some(unknown.clone()));
    assert_eq!(state_file(vst3), Err(unknown));
}

fn vst3(dir: &Dir) -> PatchReference {
    let mut reference = catalog("id", dir.file("p.fxp"));
    reference.plugin.format = "VST3".into();
    reference
}

/// One reference of each way a patch is restored, with how [`state_file`] ends
/// on a thread without plugins.
fn every_way(dir: &Dir) -> Vec<(PatchReference, String)> {
    let direct = |reference: PatchReference| {
        let names = [
            ("patch", reference.display.clone()),
            ("plugin", reference.plugin.id.clone()),
        ];
        (reference, render("patch_state_07", &names))
    };
    let no_host = || "uapmd_host.dll is not loaded on this thread".to_string();
    let floe = cmrt_server_config::FLOE_PLUGIN_ID;
    let dexed = cmrt_server_config::DEXED_PLUGIN_ID;
    let voyage = cmrt_core::voyage_voyage_preset::VOYAGE_VOYAGE_PLUGIN_ID;
    let galactic = effect(
        cmrt_core::airwindows_consolidated_preset::AIRWINDOWS_CONSOLIDATED_PLUGIN_ID,
        dir.file("Airwindows.clap"),
        "Galactic",
    );
    let unreadable = dir.file("p.pst");
    vec![
        direct(catalog(floe, dir.file("p.floe-preset"))),
        direct(catalog(dexed, dexed_cartridge(dir).join("01 Voice"))),
        direct(catalog(
            cmrt_server_config::JC303_PLUGIN_ID,
            live_tests::jc303_preset(dir),
        )),
        direct(catalog(
            cmrt_server_config::APRICOT_PLUGIN_ID,
            dir.file("p.synthpatch"),
        )),
        (galactic, no_host()),
        (
            vst3(dir),
            render("patch_state_02", &[("plugin", "id".into())]),
        ),
        (effect(voyage, unreadable, "p"), String::new()),
        (
            effect(surge_fx::PLUGIN_ID, dir.0.join("none.srgfx"), "p"),
            String::new(),
        ),
        (
            catalog("org.surge-synth-team.surge-xt", dir.file("p.fxp")),
            String::new(),
        ),
        (catalog(dexed, dir.file("p.bin")), String::new()),
    ]
}

#[test]
fn a_state_file_is_refused_for_a_patch_that_only_goes_into_an_instance() {
    let dir = Dir::new("without-instance");
    for (reference, expected) in every_way(&dir) {
        let id = reference.plugin.id.clone();
        let error = state_file(reference).unwrap_err();
        assert!(!error.is_empty(), "{id}");
        assert!(expected.is_empty() || error == expected, "{id}: {error}");
    }
}

#[test]
fn no_patch_call_misses_the_player() {
    use crate::{patch_browser, player_download, script_api};
    use serde_json::{Value, json};
    let _turn = player_download::MISSES.lock();
    assert!(patch_browser::player().is_err(), "a player is on PATH");
    assert!(player_download::take_missed());

    let call = |request: Value| -> Value {
        let request = std::ffi::CString::new(request.to_string()).unwrap();
        // SAFETY: the request outlives the call, and the reply lives until the next one.
        let reply = unsafe { std::ffi::CStr::from_ptr(script_api::call(request.as_ptr())) };
        serde_json::from_slice(reply.to_bytes()).unwrap()
    };
    for (format, id) in [
        ("CLAP", "no.such.plugin"),
        ("VST3", cmrt_server_config::DEXED_PLUGIN_ID),
        ("CLAP", cmrt_server_config::DEXED_PLUGIN_ID),
        ("CLAP", surge_fx::PLUGIN_ID),
    ] {
        let patch = json!({"format":format, "pluginId":id, "patch":"no such patch"});
        let preset = json!({"format":format, "pluginId":id, "preset":"none", "value":"none"});
        for (api, names) in [
            ("patchState", &patch),
            ("effectState", &preset),
            ("patchCheck", &patch),
            ("patchCheck", &preset),
        ] {
            let mut request = names.clone();
            request["api"] = json!(api);
            assert_eq!(call(request)["ok"], false, "{api} {format} {id}");
        }
        let mut start = patch;
        start["api"] = json!("patchJob.start");
        let job = call(start)["value"].clone();
        let state = loop {
            let got = call(json!({"api":"patchJob.get", "jobId":job}));
            match got["value"]["state"].as_str().unwrap() {
                "pending" => std::thread::yield_now(),
                state => break state.to_owned(),
            }
        };
        assert_eq!(state, "failed", "{format} {id}");
        call(json!({"api":"patchJob.release", "jobId":job}));
    }
    let dir = Dir::new("no-player");
    for (reference, _) in every_way(&dir) {
        let _ = into::check(&reference);
        assert!(into_instance(reference.clone(), 3, false).is_err());
        assert!(state_file(reference).is_err());
    }
    assert!(!player_download::take_missed());
}

#[test]
fn a_state_made_ahead_needs_no_instance() {
    let dir = Dir::new("into-ahead");
    let prepared = into::Prepared {
        reference: catalog("org.surge-synth-team.surge-xt", dir.file("p.fxp")),
        state: Some(vec![1]),
    };
    let unused = || -> Result<clap::Plugin, String> { panic!("took the instance") };
    assert_eq!(into::into(unused, prepared, true), Ok(Some(vec![1])));
}

#[test]
fn a_reused_instance_gets_the_template_from_a_new_instance() {
    unsafe extern "C" fn unused(_: i32) -> *const std::ffi::c_void {
        panic!("took a track instance")
    }
    unsafe extern "C" fn no_sysex(_: *const std::ffi::c_void, _: *const u8, _: usize) {}
    unsafe extern "C" fn refuse(
        format: *const std::ffi::c_char,
        plugin: *const std::ffi::c_char,
        _: clap::FreshUse,
        _: *mut std::ffi::c_void,
        error: *mut std::ffi::c_char,
        _: usize,
    ) -> bool {
        let text = |s| {
            unsafe { std::ffi::CStr::from_ptr(s) }
                .to_string_lossy()
                .into_owned()
        };
        let message = std::ffi::CString::new(format!("made no {} {}", text(format), text(plugin)));
        let message = message.unwrap();
        let bytes = message.as_bytes_with_nul();
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().cast(), error, bytes.len()) };
        false
    }
    unsafe extern "C" fn nothing() {}
    clap::connect(Some(clap::HostCalls {
        plugin: unused,
        sysex: no_sysex,
        fresh: refuse,
        hold: refuse,
        release: nothing,
    }));
    let dir = Dir::new("into-reused");
    let tone = effect(
        cmrt_core::tone3000_preset::TONE3000_PLUGIN_ID,
        dir.file("p.t3k"),
        "p",
    );
    let prepared = into::Prepared {
        reference: tone,
        state: None,
    };
    let unused = || -> Result<clap::Plugin, String> { panic!("took the reused instance") };
    let made = into::into(unused, prepared, false);
    clap::connect(None);
    let expected = format!(
        "made no CLAP {}",
        cmrt_core::tone3000_preset::TONE3000_PLUGIN_ID
    );
    assert_eq!(made, Err(expected));
    assert!(built::kept(cmrt_core::tone3000_preset::TONE3000_PLUGIN_ID).is_none());
}

#[test]
fn prepared_patches_carry_their_reference_and_state_to_the_host() {
    let dir = Dir::new("prepared");
    let dexed = catalog(
        cmrt_server_config::DEXED_PLUGIN_ID,
        dexed_cartridge(&dir).join("01 Voice"),
    );
    let prepared = into::prepare(dexed.clone()).unwrap();
    assert!(prepared.state.is_none());
    let read = into::Prepared::from_bytes(&prepared.to_bytes().unwrap()).unwrap();
    assert!(read.reference == dexed && read.state.is_none());
    let surge = catalog("org.surge-synth-team.surge-xt", dir.file("p.fxp"));
    let ahead = into::Prepared {
        reference: surge.clone(),
        state: Some(vec![7, 8]),
    };
    let read = into::Prepared::from_bytes(&ahead.to_bytes().unwrap()).unwrap();
    assert!(read.reference == surge && read.state == Some(vec![7, 8]));
    assert!(into::Prepared::from_bytes(b"a plugin state").is_err());
    assert!(into::Prepared::from_bytes(&[]).is_err());
}

#[test]
fn the_host_gets_the_state_to_load_or_the_error() {
    unsafe extern "C" fn keep(user: *mut std::ffi::c_void, state: *const u8, size: usize) {
        let kept = unsafe { &mut *user.cast::<Vec<u8>>() };
        kept.extend_from_slice(unsafe { std::slice::from_raw_parts(state, size) });
    }
    let call = |bytes: &[u8]| {
        let mut state: Vec<u8> = Vec::new();
        let mut error = [0 as std::ffi::c_char; 64];
        // SAFETY: every pointer outlives the call; no plugin is given.
        let ok = unsafe {
            patch_into(
                std::ptr::null(),
                bytes.as_ptr(),
                bytes.len(),
                true,
                keep,
                (&mut state as *mut Vec<u8>).cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        let error = unsafe { std::ffi::CStr::from_ptr(error.as_ptr()) };
        (ok, state, error.to_string_lossy().into_owned())
    };
    let dir = Dir::new("patch-into");
    let surge = into::Prepared {
        reference: catalog("org.surge-synth-team.surge-xt", dir.file("p.fxp")),
        state: Some(vec![1, 2, 3]),
    };
    assert_eq!(
        call(&surge.to_bytes().unwrap()),
        (true, vec![1, 2, 3], String::new())
    );
    let floe = into::Prepared {
        reference: catalog(
            cmrt_server_config::FLOE_PLUGIN_ID,
            dir.file("p.floe-preset"),
        ),
        state: None,
    };
    let (ok, state, error) = call(&floe.to_bytes().unwrap());
    assert!(!ok && state.is_empty() && error.contains("CLAP"), "{error}");
    let (ok, _, error) = call(b"a plugin state");
    assert!(!ok && !error.is_empty() && error.len() < 64);
}
