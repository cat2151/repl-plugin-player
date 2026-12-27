//! `uapmd_host.dll`'s generic entry points to a live CLAP instance.
use crate::i18n::render;
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char, c_void},
};

/// `repl_clap_plugin`: a track instance's `clap_plugin*`, or null.
pub type ClapPlugin = unsafe extern "C" fn(i32) -> *const c_void;
/// `repl_clap_sysex`: queues a MIDI SysEx message (copied) for the next
/// `process()` of a live `clap_plugin*`.
pub type ClapSysEx = unsafe extern "C" fn(*const c_void, *const u8, usize);
/// Given the `clap_plugin*` of a new instance, null when it is not CLAP.
pub type FreshUse = unsafe extern "C" fn(user: *mut c_void, plugin: *const c_void);
/// `repl_fresh_plugin(format, pluginId, use, user, error, capacity)`: calls
/// `use` with a new instance of the plugin that no track holds, then destroys
/// the instance; false fails with a NUL-terminated `error`. `repl_hold_plugin` keeps the
/// instance instead, in place of the one it kept before.
pub type FreshPlugin = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    FreshUse,
    *mut c_void,
    *mut c_char,
    usize,
) -> bool;

#[derive(Clone, Copy)]
pub struct HostCalls {
    pub plugin: ClapPlugin,
    pub sysex: ClapSysEx,
    pub fresh: FreshPlugin,
    pub hold: FreshPlugin,
    /// `repl_release_plugin`: destroys the instance that `hold` keeps, if any.
    pub release: unsafe extern "C" fn(),
}

thread_local! {
    /// Set on the control thread while `uapmd_host.dll` is loaded; plugins are called there only.
    static HOST: Cell<Option<HostCalls>> = const { Cell::new(None) };
}

pub fn connect(host: Option<HostCalls>) {
    HOST.set(host);
    super::held::forget();
}

/// Reads the descriptor of the live instance on the control thread.
pub(crate) fn is_effect(instance: i32) -> Option<bool> {
    use clap_sys::{
        plugin::clap_plugin,
        plugin_features::{CLAP_PLUGIN_FEATURE_AUDIO_EFFECT, CLAP_PLUGIN_FEATURE_INSTRUMENT},
    };

    let host = HOST.get()?;
    // SAFETY: The live CLAP instance owns its immutable descriptor and its
    // NUL-terminated feature list for the duration of this control-thread call.
    unsafe {
        let plugin = (host.plugin)(instance).cast::<clap_plugin>().as_ref()?;
        let mut features = plugin.desc.as_ref()?.features;
        if features.is_null() {
            return None;
        }
        let mut instrument = false;
        let mut effect = false;
        while !(*features).is_null() {
            let feature = CStr::from_ptr(*features);
            instrument |= feature == CLAP_PLUGIN_FEATURE_INSTRUMENT;
            effect |= feature == CLAP_PLUGIN_FEATURE_AUDIO_EFFECT;
            features = features.add(1);
        }
        (instrument != effect).then_some(effect)
    }
}

/// The state a new instance of the plugin saves, from an instance made and
/// destroyed for this call. Runs on the control (CLAP main) thread.
pub(super) fn fresh_state(format: &str, plugin_id: &str) -> Result<Vec<u8>, String> {
    let mut saved = Vec::new();
    new_instance(|host| host.fresh, format, plugin_id, &mut |plugin| {
        saved = plugin.save()?;
        Ok(())
    })?;
    Ok(saved)
}

/// Keeps a new instance of the plugin that loaded `state`, in place of the one kept before,
/// until [`release`]. Without one kept when it fails. Runs on the control thread.
pub(super) fn hold(format: &str, plugin_id: &str, state: &[u8]) -> Result<(), String> {
    let held = new_instance(|host| host.hold, format, plugin_id, &mut |plugin| {
        plugin.load(state)
    });
    if held.is_err() {
        release();
    }
    held
}

pub(super) fn release() {
    if let Some(host) = HOST.get() {
        // SAFETY: called on the control thread, where plugins are destroyed.
        unsafe { (host.release)() };
    }
}

/// Makes an instance with the entry point `make` chooses, and gives it to `act`.
fn new_instance(
    make: impl FnOnce(&HostCalls) -> FreshPlugin,
    format: &str,
    plugin_id: &str,
    act: &mut dyn FnMut(Plugin) -> Result<(), String>,
) -> Result<(), String> {
    struct Given<'a> {
        act: &'a mut dyn FnMut(Plugin) -> Result<(), String>,
        done: Option<Result<(), String>>,
    }
    unsafe extern "C" fn give(user: *mut c_void, plugin: *const c_void) {
        // SAFETY: `user` is `given` below, alive for the whole call.
        let given = unsafe { &mut *user.cast::<Given>() };
        given.done = Some(match plugin.is_null() {
            true => Err("The new instance is not a CLAP plugin".into()),
            false => (given.act)(Plugin(plugin)),
        });
    }
    let host = HOST
        .get()
        .ok_or("uapmd_host.dll is not loaded on this thread")?;
    let text = |s: &str| CString::new(s).map_err(|e| e.to_string());
    let (format, plugin_id) = (text(format)?, text(plugin_id)?);
    let mut given = Given { act, done: None };
    let mut error = [0 as c_char; 256];
    // SAFETY: every pointer outlives the call, made on the control thread.
    let made = unsafe {
        make(&host)(
            format.as_ptr(),
            plugin_id.as_ptr(),
            give,
            (&mut given as *mut Given).cast(),
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if !made {
        // SAFETY: the host NUL-terminates `error` when it fails.
        return Err(unsafe { CStr::from_ptr(error.as_ptr()) }
            .to_string_lossy()
            .into_owned());
    }
    (given.done).unwrap_or_else(|| Err("The new instance was not given".into()))
}

/// A live CLAP plugin, used on the control (CLAP main) thread within the call
/// that gave it.
#[derive(Clone, Copy)]
pub(super) struct Plugin(*const c_void);

impl Plugin {
    /// The plugin of the track instance `instance`.
    pub(super) fn of(instance: i32) -> Result<Self, String> {
        HOST.get()
            .map(|host| unsafe { (host.plugin)(instance) })
            .filter(|plugin| !plugin.is_null())
            .map(Self)
            .ok_or_else(|| render("patch_state_04", &[("instance", instance.to_string())]))
    }

    /// # Safety
    /// `plugin` is a live `clap_plugin*`, used on the control thread.
    pub(super) unsafe fn given(plugin: *const c_void) -> Self {
        Self(plugin)
    }

    pub(super) fn raw(self) -> *const c_void {
        self.0
    }

    /// Queues `sysex` for the plugin's next `process()`; the plugin takes it on
    /// its audio thread, after this returns, once it processes.
    pub(super) fn send_sysex(self, sysex: &[u8]) -> Result<(), String> {
        let host = HOST
            .get()
            .ok_or("uapmd_host.dll is not loaded on this thread")?;
        unsafe { (host.sysex)(self.0, sysex.as_ptr(), sysex.len()) };
        Ok(())
    }

    /// How the plugin displays `value` of the parameter `param`.
    pub(super) fn value_text(self, param: u32, value: f64) -> Result<String, String> {
        use clap_sys::{
            ext::params::{CLAP_EXT_PARAMS, clap_plugin_params},
            plugin::clap_plugin,
        };
        let plugin = self.0.cast::<clap_plugin>();
        let missing = || "The plugin has no clap.params extension".to_string();
        let mut text = [0 as c_char; 256];
        // SAFETY: `Plugin` is a live instance, used on the control (CLAP main) thread, and
        // the plugin NUL-terminates `text` when it succeeds.
        unsafe {
            let get_extension = (*plugin).get_extension.ok_or_else(missing)?;
            let value_to_text = get_extension(plugin, CLAP_EXT_PARAMS.as_ptr())
                .cast::<clap_plugin_params>()
                .as_ref()
                .and_then(|params| params.value_to_text)
                .ok_or_else(missing)?;
            if !value_to_text(plugin, param, value, text.as_mut_ptr(), text.len() as u32) {
                return Err(format!("The plugin does not display parameter {param}"));
            }
            Ok(CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned())
        }
    }

    /// The plugin's whole state, saved through its `clap.state` extension.
    pub(super) fn save(self) -> Result<Vec<u8>, String> {
        use clap_sys::{
            ext::state::{CLAP_EXT_STATE, clap_plugin_state},
            plugin::clap_plugin,
            stream::clap_ostream,
        };
        unsafe extern "C" fn write(
            stream: *const clap_ostream,
            buffer: *const c_void,
            size: u64,
        ) -> i64 {
            // SAFETY: `ctx` is the vector below, alive for the whole save; `buffer` holds `size` bytes.
            unsafe {
                let saved = &mut *(*stream).ctx.cast::<Vec<u8>>();
                saved.extend_from_slice(std::slice::from_raw_parts(
                    buffer.cast::<u8>(),
                    size as usize,
                ));
            }
            size as i64
        }
        let plugin = self.0.cast::<clap_plugin>();
        let missing = || "The plugin has no clap.state extension".to_string();
        // SAFETY: `Plugin` is a live instance, used on the control (CLAP main) thread.
        unsafe {
            let get_extension = (*plugin).get_extension.ok_or_else(missing)?;
            let state = get_extension(plugin, CLAP_EXT_STATE.as_ptr()).cast::<clap_plugin_state>();
            let save = state
                .as_ref()
                .and_then(|state| state.save)
                .ok_or_else(missing)?;
            let mut saved = Vec::new();
            let stream = clap_ostream {
                ctx: (&mut saved as *mut Vec<u8>).cast(),
                write: Some(write),
            };
            if !save(plugin, &stream) {
                return Err("The plugin failed to save its state".into());
            }
            Ok(saved)
        }
    }

    /// Loads `state` through the plugin's `clap.state` extension.
    fn load(self, state: &[u8]) -> Result<(), String> {
        use clap_sys::{
            ext::state::{CLAP_EXT_STATE, clap_plugin_state},
            plugin::clap_plugin,
            stream::clap_istream,
        };
        unsafe extern "C" fn read(
            stream: *const clap_istream,
            buffer: *mut c_void,
            size: u64,
        ) -> i64 {
            // SAFETY: `ctx` is the slice below, alive for the whole load; `buffer` takes `size` bytes.
            unsafe {
                let rest = &mut *(*stream).ctx.cast::<&[u8]>();
                let (now, later) = rest.split_at(rest.len().min(size as usize));
                std::ptr::copy_nonoverlapping(now.as_ptr(), buffer.cast::<u8>(), now.len());
                *rest = later;
                now.len() as i64
            }
        }
        let plugin = self.0.cast::<clap_plugin>();
        let missing = || "The plugin has no clap.state extension".to_string();
        let mut rest = state;
        let stream = clap_istream {
            ctx: (&mut rest as *mut &[u8]).cast(),
            read: Some(read),
        };
        // SAFETY: `Plugin` is a live instance, used on the control (CLAP main) thread.
        unsafe {
            let get_extension = (*plugin).get_extension.ok_or_else(missing)?;
            let load = get_extension(plugin, CLAP_EXT_STATE.as_ptr())
                .cast::<clap_plugin_state>()
                .as_ref()
                .and_then(|state| state.load)
                .ok_or_else(missing)?;
            match load(plugin, &stream) {
                true => Ok(()),
                false => Err("The plugin failed to load its state".into()),
            }
        }
    }
}
