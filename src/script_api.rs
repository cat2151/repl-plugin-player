//! Synchronous bindings to existing Rust APIs. Composition belongs to JavaScript.
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    io::Read,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

type SetPadGain = unsafe extern "C" fn(*const i32, usize) -> bool;
type ReadPadGain = unsafe extern "C" fn(i32) -> f32;

#[derive(Clone, Copy)]
pub struct PadGain {
    pub set: SetPadGain,
    /// The instances of browsed patches.
    pub set_patches: SetPadGain,
    pub read: ReadPadGain,
}

thread_local! {
    static REPLY: RefCell<CString> = RefCell::new(CString::default());
    static SEQUENCE_CHOOSE: std::cell::Cell<Option<repl_extension_api::sequence::Choose>> = const { std::cell::Cell::new(None) };
    static PAD_GAIN: std::cell::Cell<Option<PadGain>> = const { std::cell::Cell::new(None) };
}

pub fn connect_pad_gain(gain: Option<PadGain>) {
    if let Some(previous) = PAD_GAIN.replace(gain) {
        for set in [previous.set, previous.set_patches] {
            unsafe { set(std::ptr::null(), 0) };
        }
    }
}

pub fn pad_gain_meter(instance: Option<i32>) -> (Option<f32>, Option<f32>) {
    let Some(gain) = PAD_GAIN.get() else {
        return (None, None);
    };
    let read = |id| {
        let value = unsafe { (gain.read)(id) };
        value.is_finite().then_some(value)
    };
    (instance.and_then(read), read(-2))
}
pub fn set_sequence_choose(choose: repl_extension_api::sequence::Choose) {
    SEQUENCE_CHOOSE.set(Some(choose));
}
pub fn clear_sequence_choose() {
    SEQUENCE_CHOOSE.set(None);
}

// The native caller copies this pointer before another call. No panic crosses FFI.
pub unsafe extern "C" fn call(request: *const c_char) -> *const c_char {
    let result = std::panic::catch_unwind(|| {
        if request.is_null() {
            return Err(crate::i18n::t("m068").to_owned());
        }
        let input = unsafe { CStr::from_ptr(request) }
            .to_str()
            .map_err(|e| e.to_string())?;
        dispatch(&serde_json::from_str(input).map_err(|e| e.to_string())?)
    });
    let reply = match result {
        Ok(Ok(value)) => json!({"ok":true,"value":value}),
        Ok(Err(error)) => json!({"ok":false,"error":error}),
        Err(_) => json!({"ok":false,"error":crate::i18n::t("m069")}),
    };
    REPLY.with(|slot| {
        *slot.borrow_mut() = CString::new(reply.to_string()).expect("JSON escapes NUL");
        slot.borrow().as_ptr()
    })
}

/// The catalog patch `patch`, or else the effect preset `preset` with `value`.
fn named(input: &Value) -> Result<crate::patch_reference::PatchReference, String> {
    let (format, plugin_id) = (argument(input, "format")?, argument(input, "pluginId")?);
    match input["patch"].as_str() {
        Some(patch) => crate::patch_state::patch_reference(format, plugin_id, patch),
        None => crate::patch_state::effect_reference(
            format,
            plugin_id,
            argument(input, "preset")?,
            argument(input, "value")?,
        ),
    }
}

/// `patchState` and `effectState`: the patch put into the track instance
/// `instance` when given, else a state file made without one.
fn patch_state(input: &Value) -> Result<Value, String> {
    let reference = named(input)?;
    Ok(json!(match input["instance"].as_i64() {
        Some(instance) =>
            crate::patch_state::into_instance(reference, instance as i32, input["created"] == true)?,
        None => Some(crate::patch_state::state_file(reference)?),
    }))
}

fn argument<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    input[key]
        .as_str()
        .ok_or_else(|| crate::i18n::render("f025", &[("key", key.to_string())]))
}

fn dispatch(input: &Value) -> Result<Value, String> {
    match argument(input, "api")? {
        api if api.starts_with("recording.") => crate::recording::dispatch(api),
        api if api.starts_with("voicevox.") => crate::voicevox::dispatch(api, input),
        "timeline.measureTiming" => crate::timeline::measure_timing(input),
        api if api.starts_with("buffers.")
            || api == "audio.slice"
            || api == "render.take"
            || api == "render.heard" =>
        {
            crate::buffers::dispatch(api, input)
        }
        "sfzState" => {
            let sfz = crate::buffers::with(|store| {
                store.get(argument(input, "sfz")?)?;
                store.path(argument(input, "sfz")?)
            })?;
            crate::patch_state::sforzando::state_file(argument(input, "state")?, &sfz)
                .map(|path| json!(path))
        }
        "wholeSamples" => {
            crate::patch_state::sforzando::whole_file(argument(input, "stateFile")?.as_ref())
                .map(|path| json!(path))
        }
        "heldInstance.hold" => crate::patch_state::held::hold(
            argument(input, "format")?,
            argument(input, "pluginId")?,
            argument(input, "stateFile")?.as_ref(),
            argument(input, "snippet")?,
        )
        .map(|made| json!(made)),
        "heldInstance.release" => {
            crate::patch_state::held::release();
            Ok(Value::Null)
        }
        api if api.starts_with("patchJob.") => crate::patch_jobs::dispatch(api, input),
        api if api.starts_with("patchTiming.") => crate::patch_timing::dispatch(api, input),
        "patchCatalog" => {
            crate::patch_catalog::list(argument(input, "role")?, argument(input, "kind")?)
        }
        "patchCatalog.reload" => {
            crate::patch_catalog::reload();
            Ok(Value::Null)
        }
        "patchCatalog.instruments" => crate::patch_catalog::instruments(input["plugin"].as_str()),
        "patchCatalog.drumKits" => crate::patch_catalog::drum_kits(),
        "effectCatalog" => crate::effect_catalog::list(),
        "catalogs.ready" => Ok(json!(
            crate::patch_catalog::idle() && crate::effect_catalog::idle()
        )),
        api @ ("audio.setPadAutoGain" | "audio.setPatchAutoGain") => {
            let instances: Vec<i32> =
                serde_json::from_value(input["instances"].clone()).map_err(|e| e.to_string())?;
            let gain = PAD_GAIN.get().ok_or("Pad auto gain is not loaded")?;
            let set = match api {
                "audio.setPadAutoGain" => gain.set,
                _ => gain.set_patches,
            };
            if unsafe { set(instances.as_ptr(), instances.len()) } {
                Ok(Value::Null)
            } else {
                Err("Expected up to 16 distinct instance IDs".into())
            }
        }
        // A script that blocks the control thread for long (an E2E cell) marks its own passes.
        "frameMonitor.beat" => {
            crate::frame_monitor::beat();
            Ok(Value::Null)
        }
        "power.setMinProcessorState" => {
            let percent = input["percent"].as_u64().filter(|&p| p <= 100);
            let percent = percent.ok_or(crate::i18n::t("min_processor_state_range"))?;
            crate::min_processor_state::set(percent as u32).map(|()| Value::Null)
        }
        "snippet.source" => Ok(json!(
            crate::snippets::Library::default().source(argument(input, "name")?)?
        )),
        "app.allowMultipleInstances" => {
            let allow = input["allow"].as_bool().ok_or("allow: boolean")?;
            crate::status::save_multiple_instances(&crate::status::path()?, allow)?;
            Ok(json!(allow))
        }
        "test.recordWav" => crate::master_wav::start(argument(input, "path")?).map(|p| json!(p)),
        "test.stopWav" => {
            crate::master_wav::stop().map(|(path, frames)| json!({"path": path, "frames": frames}))
        }
        "test.wavLevels" => {
            let frames = input["frames"].as_u64().filter(|&frames| frames > 0);
            let frames = frames.ok_or("Expected a positive number of frames")?;
            crate::master_wav::levels(argument(input, "path")?, frames as usize)
                .map(|levels| json!(levels))
        }
        api if api.starts_with("ui.")
            || api == "app.restart"
            || api.starts_with("patternSong.") =>
        {
            crate::script_ui::dispatch(api, input)
        }
        "editor.replace" => {
            let olds = input["old"].as_array().into_iter().flatten();
            let olds: Vec<&str> = olds.filter_map(Value::as_str).collect();
            crate::script_editor::scripted::replace(&olds, argument(input, "new")?)
        }
        api if api.starts_with("keys.") => crate::keybinds::dispatch(api, input),
        api if api.starts_with("stepSequencer.") => {
            ::step_sequencer::pane_model::dispatch(api, input)
        }
        api if api.starts_with("patchBrowser.") => crate::patch_browse::dispatch(api, input),
        "text" => {
            let key = argument(input, "key")?;
            if let Some(values) = input.get("values") {
                Ok(json!(crate::i18n::formatted(key, values)?))
            } else {
                Ok(json!(crate::i18n::text(key)?))
            }
        }
        "cmrt_chord.resolve_chord_or_mml" => {
            let resolved = cmrt_chord::resolve_chord_or_mml(argument(input, "input")?);
            Ok(json!({"mml":resolved.mml,"from_chord":resolved.from_chord}))
        }
        "cmrt_chord.note_progression" => Ok(json!(cmrt_chord::note_progression(argument(
            input, "input"
        )?)?)),
        "sequence.choose" => {
            let candidates =
                serde_json::from_value::<Vec<Vec<Vec<u8>>>>(input["candidates"].clone())
                    .map_err(|e| e.to_string())?;
            let previous = serde_json::from_value::<Vec<Vec<u8>>>(input["previous"].clone())
                .map_err(|e| e.to_string())?;
            let max = serde_json::from_value::<u8>(input["maxLeap"].clone())
                .map_err(|e| e.to_string())?;
            let pin = serde_json::from_value::<Option<usize>>(input["pin"].clone())
                .map_err(|e| e.to_string())?;
            SEQUENCE_CHOOSE
                .get()
                .ok_or("Rust sequence DLL is not loaded")?(
                &candidates, &previous, max, pin
            )
            .map(|path| json!(path))
            .ok_or_else(|| "No voicing satisfies the maximum leap".into())
        }
        "mmlabc_to_smf.mml_to_smf_bytes" => {
            let bytes = mmlabc_to_smf::mml_to_smf_bytes(argument(input, "mml")?)
                .map_err(|e| e.to_string())?;
            Ok(json!(bytes))
        }
        "mmlabc_to_smf.mml_preprocessor.extract_embedded_json" => {
            let result =
                mmlabc_to_smf::mml_preprocessor::extract_embedded_json(argument(input, "mml")?);
            Ok(
                json!({"embedded_json": result.embedded_json, "remaining_mml": result.remaining_mml,
                "remaining_offset": result.remaining_offset}),
            )
        }
        "mmlabc_to_smf.pass1_parser.parse_mml" => {
            let mml = argument(input, "mml")?;
            if input["strict"] == true {
                let mut parser = tree_sitter::Parser::new();
                parser
                    .set_language(&mmlabc_to_smf::tree_sitter_mml::language())
                    .map_err(|error| error.to_string())?;
                let tree = parser.parse(mml, None).ok_or("Could not parse MML")?;
                if tree.root_node().has_error() {
                    return Err("Invalid MML syntax".into());
                }
            }
            Ok(json!(mmlabc_to_smf::pass1_parser::parse_mml(mml)))
        }
        "mmlabc_to_smf.pass2_ast.tokens_to_ast" => {
            let tokens: Vec<mmlabc_to_smf::types::Token> =
                serde_json::from_value(input["tokens"].clone()).map_err(|e| e.to_string())?;
            Ok(json!(mmlabc_to_smf::pass2_ast::tokens_to_ast(&tokens)))
        }
        "mmlabc_to_smf.pass3_events.ast_to_events" => {
            let ast = serde_json::from_value(input["ast"].clone()).map_err(|e| e.to_string())?;
            let drums = input["use_drum_channel_for_128"]
                .as_bool()
                .ok_or("Expected drum mapping flag")?;
            Ok(json!(mmlabc_to_smf::pass3_events::ast_to_events(
                &ast, drums
            )))
        }
        "mmlabc_to_smf.pass4_midi.save_midi_file" => {
            let bytes: Vec<u8> = serde_json::from_value(input["bytes"].clone())
                .map_err(|e| crate::i18n::render("f026", &[("e", format!("{}", e))]))?;
            mmlabc_to_smf::pass4_midi::save_midi_file(&bytes, argument(input, "filepath")?)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "generatedMidiPath" => Ok(json!(generated_midi_path()?)),
        "projectsDirectory" => {
            let directory = crate::resources::user_directory()?.join("projects");
            std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            Ok(json!(directory))
        }
        "patchCheck" => crate::patch_timing::part("check", || {
            crate::patch_state::check(&named(input)?).map(|()| Value::Null)
        }),
        "patchState" | "effectState" => crate::patch_timing::part("state", || patch_state(input)),
        "project.patchReferences.load" => Ok(crate::project_patches::load(input)),
        "project.patchReferences.save" => Ok(crate::project_patches::save(input)),
        "project.catSmfEditorSource" => crate::project_source::status(input),
        "sourceRoot" => Ok(json!(crate::resources::source_root())),
        "file.read" => {
            let path = argument(input, "filepath")?;
            Ok(json!(
                std::fs::read(path).map_err(|e| format!("{path}: {e}"))?
            ))
        }
        "file.list" => list_directory(argument(input, "directory")?),
        "zlib.decompress" => {
            let bytes: Vec<u8> =
                serde_json::from_value(input["bytes"].clone()).map_err(|e| e.to_string())?;
            let mut inflated = Vec::new();
            flate2::read::ZlibDecoder::new(bytes.as_slice())
                .read_to_end(&mut inflated)
                .map_err(|e| e.to_string())?;
            Ok(json!(inflated))
        }
        other => Err(crate::i18n::render("f027", &[("other", other.to_string())])),
    }
}

/// The directory's entries in name order, without descending into subdirectories.
fn list_directory(directory: &str) -> Result<Value, String> {
    let error = |e: std::io::Error| format!("{directory}: {e}");
    let mut entries = std::fs::read_dir(directory)
        .map_err(error)?
        .map(|entry| {
            let entry = entry.map_err(error)?;
            Ok((
                entry.file_name().to_string_lossy().into_owned(),
                entry.file_type().map_err(error)?.is_dir(),
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    entries.sort();
    Ok(json!(
        entries
            .into_iter()
            .map(|(name, directory)| json!({"name":name,"directory":directory}))
            .collect::<Vec<_>>()
    ))
}

fn generated_midi_path() -> Result<String, String> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let directory = crate::resources::user_directory()
        .map_err(|_| crate::i18n::t("m064"))?
        .join(crate::retention::MIDI_DIRECTORY);
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    loop {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!("{timestamp}-{}-{sequence}.mid", std::process::id()));
        if !path.try_exists().map_err(|e| e.to_string())? {
            return path
                .into_os_string()
                .into_string()
                .map_err(|_| crate::i18n::t("m070").into());
        }
    }
}
