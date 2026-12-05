//! The editor's copy of the timeline, read again every 100 ms and after a change the
//! editor makes.
use super::Editor;
use std::time::Instant;

impl Editor {
    pub(super) fn refresh_timeline(&mut self) {
        if let Some(control) = &self.control {
            let wants_graph = self.layout.extensions.iter().any(|name| {
                name == crate::extension::SIGNAL_GRAPH
                    || crate::extension::EFFECT_COMPARISONS.contains(&name.as_str())
            });
            match control.read_snapshot(wants_graph) {
                Ok(mut snapshot) => {
                    self.signal_graph = snapshot
                        .light
                        .as_object_mut()
                        .and_then(|snapshot| snapshot.remove("signalGraph"))
                        .and_then(|graph| serde_json::from_value(graph).ok());
                    self.timeline = Some(snapshot);
                    self.timeline_at = Instant::now();
                    self.timeline_error.clear();
                }
                Err(error) => {
                    self.timeline = None;
                    self.signal_graph = None;
                    self.timeline_error = error;
                }
            }
            self.follow_timeline();
            self.write_back_pattern();
            self.write_back_song();
            self.follow_song_tempo();
        }
    }
}
