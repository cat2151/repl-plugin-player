//! Puts a patch into a live instance of its plugin. Some plugins take the patch
//! directly ([`Live`]); for the rest the instance loads a state, built on the
//! state of a new instance when the plugin needs a template.
use super::{
    built, clap, clap::Plugin, converted, dexed, floe, jc303, nakst, state, surge_fx, templated,
};
use crate::patch_reference::{PatchReference, Source};
use cmrt_server_config::{
    ALTITUDE_PLUGIN_ID, APRICOT_PLUGIN_ID, DEXED_PLUGIN_ID, FLOE_PLUGIN_ID, JC303_PLUGIN_ID,
};
use std::{
    ffi::{c_char, c_void},
    path::Path,
};

/// A patch that only the live instance can be given: cmrt would make its state
/// with another plugin host, so [`prepare`] makes none.
pub(super) enum Live<'a> {
    Dexed(&'a Path),
    Floe(&'a Path),
    Jc303(&'a Path),
    Nakst(&'a Path),
}

impl<'a> Live<'a> {
    pub(super) fn of(reference: &'a PatchReference) -> Option<Self> {
        let Source::Catalog { path, .. } = &reference.source else {
            return None;
        };
        if reference.plugin.format != "CLAP" {
            return None;
        }
        match reference.plugin.id.as_str() {
            DEXED_PLUGIN_ID => Some(Self::Dexed(path)),
            FLOE_PLUGIN_ID => Some(Self::Floe(path)),
            JC303_PLUGIN_ID => Some(Self::Jc303(path)),
            APRICOT_PLUGIN_ID | ALTITUDE_PLUGIN_ID => Some(Self::Nakst(path)),
            _ => None,
        }
    }

    /// Fails as [`Self::put`] would on a patch that cannot be read, without an instance.
    pub(super) fn check(&self) -> Result<(), String> {
        match self {
            Self::Dexed(path) => dexed::voice(path).map(|_| ()),
            Self::Floe(path) => floe::check(path),
            Self::Jc303(path) => jc303::check(path),
            Self::Nakst(path) => nakst::check(path),
        }
    }

    /// As [`into`].
    fn put(&self, plugin: Plugin, fresh: bool) -> Result<Option<Vec<u8>>, String> {
        match self {
            Self::Dexed(path) => plugin.send_sysex(&dexed::voice(path)?)?,
            Self::Floe(path) => floe::load(plugin, path)?,
            Self::Jc303(path) => {
                let template = template(|| Ok(plugin), "CLAP", JC303_PLUGIN_ID, fresh)?;
                return jc303::state(plugin, &template, path).map(Some);
            }
            Self::Nakst(path) => nakst::load(plugin, path)?,
        }
        Ok(None)
    }
}

/// The plugin's template. Without a kept one, the state of the instance is kept
/// when `fresh` tells it is new, else of another new instance made for it.
fn template(
    plugin: impl FnOnce() -> Result<Plugin, String>,
    format: &str,
    id: &str,
    fresh: bool,
) -> Result<Vec<u8>, String> {
    if let Some(template) = built::kept(id) {
        return Ok(template);
    }
    let template = crate::patch_timing::part("template", || match fresh {
        true => plugin()?.save(),
        false => clap::fresh_state(format, id),
    })?;
    built::keep(id, template.clone());
    Ok(template)
}

/// Fails as [`into`] would on a patch it cannot read, before an instance exists.
pub(super) fn check(reference: &PatchReference) -> Result<(), String> {
    if let Some(live) = Live::of(reference) {
        return live.check();
    }
    if templated(reference) {
        return built::check(&reference.plugin.id, &reference.source);
    }
    if let Some(preset) = surge_fx::preset(reference) {
        return surge_fx::state(preset).map(|_| ());
    }
    converted(reference).map(|_| ())
}

/// A checked patch, with the state made ahead unless it takes the live instance
/// ([`Live`]) or a template not kept yet.
pub(super) struct Prepared {
    pub(super) reference: PatchReference,
    pub(super) state: Option<Vec<u8>>,
}

/// Runs on any thread.
pub(super) fn prepare(reference: PatchReference) -> Result<Prepared, String> {
    let state = if let Some(live) = Live::of(&reference) {
        live.check().map(|()| None)?
    } else if templated(&reference) {
        match built::kept(&reference.plugin.id) {
            Some(template) => Some(built::build(
                &template,
                &reference.plugin.id,
                &reference.source,
            )?),
            None => built::check(&reference.plugin.id, &reference.source).map(|()| None)?,
        }
    } else {
        Some(state(&reference)?)
    };
    Ok(Prepared { reference, state })
}

impl Prepared {
    /// The reference's JSON after its length (u32, little-endian), then the
    /// state when there is one.
    pub(super) fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let json = serde_json::to_vec(&self.reference).map_err(|e| e.to_string())?;
        let length = u32::try_from(json.len()).map_err(|e| e.to_string())?;
        let state = self.state.as_deref().unwrap_or_default();
        Ok([&length.to_le_bytes(), json.as_slice(), state].concat())
    }

    pub(super) fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let malformed = || "Not a prepared patch".to_string();
        let (length, rest) = bytes.split_first_chunk::<4>().ok_or_else(malformed)?;
        let length = u32::from_le_bytes(*length) as usize;
        let json = rest.get(..length).ok_or_else(malformed)?;
        let reference = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let state = &rest[length..];
        Ok(Self {
            reference,
            state: (!state.is_empty()).then(|| state.to_vec()),
        })
    }
}

/// The patch put into `plugin`: `None` when it went in directly, else the state
/// the caller loads into the instance. `fresh` tells the instance is new. Runs on
/// the control (CLAP main) thread; `plugin` is called only when needed.
pub(super) fn into(
    plugin: impl FnOnce() -> Result<Plugin, String>,
    prepared: Prepared,
    fresh: bool,
) -> Result<Option<Vec<u8>>, String> {
    let reference = &prepared.reference;
    if let Some(live) = Live::of(reference) {
        return live.put(plugin()?, fresh);
    }
    if let Some(state) = prepared.state {
        return Ok(Some(state));
    }
    if !templated(reference) {
        return Err("The patch was prepared without its state".into());
    }
    let id = reference.plugin.id.as_str();
    let template = template(plugin, &reference.plugin.format, id, fresh)?;
    built::build(&template, id, &reference.source).map(Some)
}

/// Receives the state the host loads into the instance next.
pub type StateOut = unsafe extern "C" fn(user: *mut c_void, state: *const u8, size: usize);

/// `uapmd_host.dll`'s `repl_set_patch_into`: [`into`] for an evolve host, called on
/// the control thread after it made the instance and before the instance
/// plays. `prepared` is a file [`Prepared::to_bytes`] wrote; `plugin` is the
/// instance's `clap_plugin*`, null when it is not CLAP. A state to load goes to
/// `state`; false fails with `error`.
///
/// # Safety
/// `plugin` is null or a live `clap_plugin*`, `prepared` holds `size` bytes and
/// `error` `capacity` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn patch_into(
    plugin: *const c_void,
    prepared: *const u8,
    size: usize,
    fresh: bool,
    state: StateOut,
    user: *mut c_void,
    error: *mut c_char,
    capacity: usize,
) -> bool {
    let bytes = unsafe { std::slice::from_raw_parts(prepared, size) };
    let instance = || {
        (!plugin.is_null())
            .then(|| unsafe { Plugin::given(plugin) })
            .ok_or_else(|| "The instance is not a CLAP plugin".to_string())
    };
    let result = std::panic::catch_unwind(|| into(instance, Prepared::from_bytes(bytes)?, fresh))
        .unwrap_or_else(|_| Err("Putting the patch into the instance panicked".into()));
    match result {
        Ok(made) => {
            if let Some(made) = made {
                unsafe { state(user, made.as_ptr(), made.len()) };
            }
            true
        }
        Err(message) => {
            if capacity > 0 {
                let mut length = message.len().min(capacity - 1);
                while !message.is_char_boundary(length) {
                    length -= 1;
                }
                unsafe {
                    std::ptr::copy_nonoverlapping(message.as_ptr(), error.cast::<u8>(), length);
                    *error.add(length) = 0;
                }
            }
            false
        }
    }
}
