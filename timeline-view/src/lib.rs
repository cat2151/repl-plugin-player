//! The UAPMD timeline read as plain data: the snapshot JSON that `uapmd_host` returns, split
//! by cost, and its projection into tracks, clips, notes and events on a beat axis. Panes and
//! their layer crates read these types as they are; they follow UAPMD and are not kept stable.
mod arpeggio_clip;
pub mod clock;
mod events;
pub mod notes;
mod plugin_names;
pub mod projection;
mod sequence_clip;
pub mod snapshot;

pub use snapshot::Snapshot;
