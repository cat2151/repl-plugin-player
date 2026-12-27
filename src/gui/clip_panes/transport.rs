//! Playback and its repeat as a pane asks, at timeline positions in seconds.
use super::super::Editor;
use crate::resources::Source;
use eframe::egui;
use repl_extension_api::clips::Request;
use serde_json::json;
use std::time::{Duration, Instant};
use timeline_view::projection::View;

static PLAY: Source = Source::new(
    "src/event-list-play.js",
    include_str!("../../event-list-play.js"),
);

/// Playback a pane started to stop at `end` seconds once `until` has passed.
pub(in crate::gui) struct Ending {
    end: f64,
    until: Instant,
}

impl Editor {
    /// Carries out a pane's `Play`, `Stop`, `Repeat` or `ClearRepeat`; a failure is shown
    /// under `stage`.
    pub(in crate::gui) fn transport(
        &mut self,
        ctx: &egui::Context,
        view: &View,
        request: Request,
        stage: &str,
    ) {
        let args = match request {
            Request::Play { beat, .. } => json!({"action": "play", "seconds": view.seconds(beat)}),
            Request::Stop => json!({"action": "stop"}),
            Request::Repeat { start, end } => json!({"action": "repeat",
                "start": view.seconds(start), "end": view.seconds(end)}),
            Request::ClearRepeat => json!({"action": "clearRepeat"}),
            Request::Audition { .. } | Request::Edit(_) | Request::Undo => return,
        };
        if let Request::Play { .. } | Request::Stop = request {
            self.clip_panes.ending = None;
        }
        self.eval_playback_in(args, stage);
        if let Request::Play {
            beat,
            end: Some(end),
        } = request
        {
            let (start, end) = (view.seconds(beat), view.seconds(end));
            let wait = Duration::from_secs_f64((end - start).max(0.0));
            self.clip_panes.ending = Some(Ending {
                end,
                until: Instant::now() + wait,
            });
            ctx.request_repaint_after(wait);
        }
    }

    /// Stops the playback a pane started once it has reached its end.
    pub(in crate::gui) fn stop_due_playback(&mut self) {
        let due = self.clip_panes.ending.as_ref();
        if !due.is_some_and(|ending| Instant::now() >= ending.until) {
            return;
        }
        if let Some(Ending { end, .. }) = self.clip_panes.ending.take() {
            self.eval_playback(json!({"action": "stopAt", "end": end}));
        }
    }

    /// Stops the timeline's playback, if it plays; a failure is shown under `stage`.
    pub(in crate::gui) fn stop_playback(&mut self, stage: &str) {
        self.eval_playback_in(json!({"action": "stop"}), stage);
    }

    /// Loops the timeline from the first to the second of `range` in seconds, or nothing
    /// without it; a failure is shown under `stage`.
    pub(in crate::gui) fn set_loop(&mut self, range: Option<(f64, f64)>, stage: &str) {
        let args = match range {
            Some((start, end)) => json!({"action": "repeat", "start": start, "end": end}),
            None => json!({"action": "clearRepeat"}),
        };
        self.eval_playback_in(args, stage);
    }

    fn eval_playback(&mut self, args: serde_json::Value) {
        self.eval_playback_in(args, crate::i18n::t("pane_event_list"));
    }

    fn eval_playback_in(&mut self, args: serde_json::Value, stage: &str) {
        let result = match (self.control.as_mut(), PLAY.text()) {
            (None, _) => Err(crate::i18n::t("m061").to_owned()),
            (_, Err(error)) => Err(error),
            (Some(control), Ok(script)) => {
                control.eval(&format!("({script})({args})"), "Event List playback")
            }
        };
        if let Err(error) = result {
            self.error(stage, error);
        }
    }
}

#[cfg(test)]
impl super::ClipPanes {
    /// Where the playback a pane started stops by itself, in seconds.
    pub(in crate::gui) fn ending_seconds(&self) -> Option<f64> {
        self.ending.as_ref().map(|ending| ending.end)
    }
}
