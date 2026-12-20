use super::Control;
use crate::catalog_refresh::Refresh;
use serde_json::{Value, json};
use std::time::Instant;

impl Control {
    /// Starts the one scan that refreshes a cached catalog, once `active` (input or
    /// pending work) has been false for a while after Ready. Scripts go on with the old
    /// catalog until the host takes the new one between two of its calls.
    pub fn refresh_catalog_when_idle(&mut self, active: bool) -> Result<(), String> {
        if !self.ready || self.stopping || !self.refresh.should_start(active, Instant::now()) {
            return Ok(());
        }
        self.host.call(json!({"command":"refresh"}))?;
        self.log.event(
            "catalog_refresh_started",
            json!({"api":"AppModel::notifyUiReady / notifyPersistentStorageReady"}),
        )
    }
    pub fn refreshing(&self) -> bool {
        self.refresh == Refresh::Running
    }
    pub(super) fn observe_refresh(&mut self, state: &Value) -> Result<(), String> {
        if self.refresh != Refresh::Running || state["scanned"] != true {
            return Ok(());
        }
        self.refresh = Refresh::Done;
        // A failed refresh leaves the cached catalog in place.
        self.log.event(
            "catalog_refresh_finished",
            json!({"catalogCount":state["catalogCount"],"scanError":state["scanError"]}),
        )
    }
}
