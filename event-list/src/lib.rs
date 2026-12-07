//! The event list pane read from the timeline: a track's events as rows, and the changes the
//! pane asks for as the stored events each clip loses and gains. Running those changes in the
//! project is the app's.
mod plan;
mod rows;

pub use plan::plan;
pub use rows::events;
