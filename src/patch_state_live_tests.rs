//! Patches that only the live instance can be given.
use super::into_tests::dexed_cartridge;
use super::tests::{Dir, catalog};
use super::*;
use clap_sys::{
    ext::{
        params::{CLAP_EXT_PARAMS, clap_plugin_params},
        preset_load::{CLAP_EXT_PRESET_LOAD_COMPAT, clap_plugin_preset_load},
        state::{CLAP_EXT_STATE, clap_plugin_state},
    },
    factory::preset_discovery::{
        CLAP_PRESET_DISCOVERY_LOCATION_FILE, CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
    },
    plugin::{clap_plugin, clap_plugin_descriptor},
    stream::clap_ostream,
};
use cmrt_core::surge_fx_preset::juce_xml;
use cmrt_server_config::{
    ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID, DEXED_PLUGIN_ID, FLOE_PLUGIN_ID, JC303_PLUGIN_ID,
};
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
};

pub(super) fn jc303_preset(dir: &Dir) -> PathBuf {
    let path = dir.file("p.json");
    std::fs::write(&path, r#"{"values":{"filterType":"Spicy"}}"#).unwrap();
    path
}

fn factory_patch(dir: &Dir) -> PathBuf {
    dir.file("Altitude.clap")
        .join("patches/Factory Pads/PD A.synthpatch")
}

/// `D:/plugin.clap`, the bundle of these references, does not exist: preparing
/// one in a plugin host of its own would fail.
#[test]
fn a_patch_of_a_live_instance_is_prepared_without_one() {
    let dir = Dir::new("live");
    for (id, patch) in [
        (FLOE_PLUGIN_ID, dir.file("p.floe-preset")),
        (DEXED_PLUGIN_ID, dexed_cartridge(&dir).join("01 Voice")),
        (JC303_PLUGIN_ID, jc303_preset(&dir)),
        (APRICOT_PLUGIN_ID, dir.file("p.synthpatch")),
        (ALTITUDE_PLUGIN_ID, factory_patch(&dir)),
    ] {
        let reference = catalog(id, patch);
        assert_eq!(into::check(&reference), Ok(()), "{id}");
        let prepared = into::prepare(reference).unwrap();
        assert!(prepared.state.is_none(), "{id}");
        // No uapmd_host.dll on the test thread: the instance is not found, and nothing else is tried.
        let missing = || Err::<clap::Plugin, _>("instance 3".to_string());
        let loaded = into::into(missing, prepared, true);
        assert_eq!(loaded, Err("instance 3".into()), "{id}");
    }
}

#[test]
fn an_unreadable_patch_of_a_live_instance_is_refused_without_one() {
    let dir = Dir::new("live-unreadable");
    for (id, patch) in [
        (FLOE_PLUGIN_ID, dir.0.join("none.floe-preset")),
        (DEXED_PLUGIN_ID, dir.file("Set/Broken.syx").join("01 Voice")),
        (JC303_PLUGIN_ID, dir.0.join("none.json")),
        (JC303_PLUGIN_ID, dir.file("broken.json")),
        (APRICOT_PLUGIN_ID, dir.0.join("none.synthpatch")),
        (ALTITUDE_PLUGIN_ID, dir.file("p.fxp")),
    ] {
        let reference = catalog(id, patch);
        assert!(into::check(&reference).is_err(), "{id}");
        assert!(into::prepare(reference).is_err(), "{id}");
    }
}

const TEMPLATE: &str = r#"<APVTS><PARAM id="filterType" value="0.0"/></APVTS>"#;

thread_local! {
    /// What the plugin below was asked to load: the location kind, path and key.
    static LOADED: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn from_location(
    _: *const clap_plugin,
    kind: u32,
    path: *const c_char,
    key: *const c_char,
) -> bool {
    let text = |s: *const c_char| match s.is_null() {
        true => String::new(),
        false => unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned(),
    };
    LOADED.with_borrow_mut(|loaded| loaded.push((kind, text(path), text(key))));
    true
}
static PRESET_LOAD: clap_plugin_preset_load = clap_plugin_preset_load {
    from_location: Some(from_location),
};

/// The two choices of every parameter.
unsafe extern "C" fn value_to_text(
    _: *const clap_plugin,
    _: u32,
    value: f64,
    text: *mut c_char,
    capacity: u32,
) -> bool {
    let name = if value < 0.5 { c"Clean" } else { c"Spicy" }.to_bytes_with_nul();
    assert!(name.len() <= capacity as usize);
    unsafe { std::ptr::copy_nonoverlapping(name.as_ptr().cast(), text, name.len()) };
    true
}
static PARAMS: clap_plugin_params = clap_plugin_params {
    count: None,
    get_info: None,
    get_value: None,
    value_to_text: Some(value_to_text),
    text_to_value: None,
    flush: None,
};

unsafe extern "C" fn save(_: *const clap_plugin, stream: *const clap_ostream) -> bool {
    let state = juce_xml::encode(TEMPLATE);
    let stream = unsafe { &*stream };
    let size = state.len() as u64;
    unsafe { stream.write.unwrap()(stream, state.as_ptr().cast(), size) == size as i64 }
}
static STATE: clap_plugin_state = clap_plugin_state {
    save: Some(save),
    load: None,
};

unsafe extern "C" fn extension(_: *const clap_plugin, id: *const c_char) -> *const c_void {
    let id = unsafe { CStr::from_ptr(id) };
    if id == CLAP_EXT_PRESET_LOAD_COMPAT {
        (&raw const PRESET_LOAD).cast()
    } else if id == CLAP_EXT_PARAMS {
        (&raw const PARAMS).cast()
    } else if id == CLAP_EXT_STATE {
        (&raw const STATE).cast()
    } else {
        std::ptr::null()
    }
}

fn put(reference: PatchReference) -> Result<Option<Vec<u8>>, String> {
    let plugin = clap_plugin {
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
    };
    // SAFETY: the plugin above lives through the call, on this thread.
    let given = || Ok(unsafe { clap::Plugin::given((&raw const plugin).cast()) });
    into::into(given, into::prepare(reference).unwrap(), true)
}

#[test]
fn a_synthpatch_is_loaded_by_key_or_by_file() {
    let dir = Dir::new("live-synthpatch");
    let user = dir.file("mine.synthpatch");
    let factory = catalog(ALTITUDE_PLUGIN_ID, factory_patch(&dir));
    assert_eq!(put(factory), Ok(None));
    assert_eq!(put(catalog(APRICOT_PLUGIN_ID, user.clone())), Ok(None));
    let key = "patches/Factory Pads/PD A.synthpatch".to_string();
    let path = user.to_str().unwrap().to_string();
    assert_eq!(
        LOADED.take(),
        [
            (CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN, String::new(), key),
            (CLAP_PRESET_DISCOVERY_LOCATION_FILE, path, String::new()),
        ]
    );
}

#[test]
fn a_jc303_preset_takes_the_choice_numbers_of_the_instance() {
    let dir = Dir::new("live-jc303");
    let preset = jc303_preset(&dir);
    let made = put(catalog(JC303_PLUGIN_ID, preset.clone())).unwrap();
    let xml = juce_xml::decode(&made.unwrap()).unwrap();
    let state = xmltree::Element::parse(xml.as_bytes()).unwrap();
    let filter = state.get_child("PARAM").unwrap();
    assert_eq!(filter.attributes["value"], "1");
    assert_eq!(
        built::kept(JC303_PLUGIN_ID).unwrap(),
        juce_xml::encode(TEMPLATE)
    );
    std::fs::write(&preset, r#"{"values":{"filterType":"None"}}"#).unwrap();
    let unknown = put(catalog(JC303_PLUGIN_ID, preset)).unwrap_err();
    assert!(unknown.contains("None"), "{unknown}");
}
