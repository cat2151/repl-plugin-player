//! The Rust audio-engine DLL the UAPMD host DLL loads: asynchronous plugin switching
//! for evolve (requests return at once and are settled by polling, with a generation
//! counter that turns folded cycles stale), the sample clock and voicing choice.
pub mod activity;
#[cfg(test)]
mod alloc_count;
pub mod arpeggio;
mod arpeggio_api;
pub mod builder;
pub mod clock;
pub mod ffi;
pub mod host;
mod latest;
pub mod layout;
pub mod level;
pub mod loader;
pub mod ownership;
mod pad_gain;
pub mod playback;
pub mod pool;
pub mod preload;
mod sequence_api;
mod shared_place;
#[cfg(test)]
mod test_host;
mod ump;
mod voicing;
