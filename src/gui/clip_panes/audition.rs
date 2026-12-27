//! Notes a pane asks to hear, sounded on its track's instrument until their length passes.
use super::super::Editor;
use crate::resources::Source;
use eframe::egui;
use repl_extension_api::clips::{NoteOn, Request};
use serde_json::json;
use std::time::{Duration, Instant};
use timeline_view::projection::View;

static AUDITION: Source = Source::new(
    "src/event-list-audition.js",
    include_str!("../../event-list-audition.js"),
);

pub(in crate::gui) struct Sounding {
    track: usize,
    notes: Vec<NoteOn>,
    until: Instant,
}

impl Editor {
    /// Carries out a pane's `request` on the track `track_id` it shows.
    pub(super) fn request(
        &mut self,
        ctx: &egui::Context,
        view: &View,
        track_id: &str,
        request: Request,
    ) {
        let (notes, start, length) = match request {
            Request::Audition {
                notes,
                start,
                length,
            } => (notes, start, length),
            Request::Edit(changes) => return self.edit(view, track_id, changes),
            Request::Undo => return self.undo(),
            transport => {
                let stage = crate::i18n::t("pane_event_list");
                return self.transport(ctx, view, transport, stage);
            }
        };
        self.stop_audition();
        let Some(track) = view.tracks.iter().find(|track| track.id == track_id) else {
            return;
        };
        if notes.is_empty() {
            return;
        }
        let seconds = (view.seconds(start + length) - view.seconds(start)).max(0.0);
        if let Err(error) = self.send(track.index, &notes, true) {
            return self.error(crate::i18n::t("pane_event_list"), error);
        }
        let wait = Duration::from_secs_f64(seconds);
        self.clip_panes.sounding = Some(Sounding {
            track: track.index,
            notes,
            until: Instant::now() + wait,
        });
        ctx.request_repaint_after(wait);
    }

    /// Stops the auditioned notes once their length has passed.
    pub(in crate::gui) fn stop_due_audition(&mut self) {
        let due = self.clip_panes.sounding.as_ref();
        if due.is_some_and(|sounding| Instant::now() >= sounding.until) {
            self.stop_audition();
        }
    }

    fn stop_audition(&mut self) {
        if let Some(sounding) = self.clip_panes.sounding.take()
            && let Err(error) = self.send(sounding.track, &sounding.notes, false)
        {
            self.error(crate::i18n::t("pane_event_list"), error);
        }
    }

    fn send(&mut self, track: usize, notes: &[NoteOn], on: bool) -> Result<(), String> {
        let control = self
            .control
            .as_mut()
            .ok_or_else(|| crate::i18n::t("m061"))?;
        let notes: Vec<_> = notes
            .iter()
            .map(|note| {
                json!({"group": note.group, "channel": note.channel, "note": note.key,
                    "velocity": note.velocity})
            })
            .collect();
        let args = json!({"trackIndex": track, "notes": notes, "on": on});
        control.eval(
            &format!("({})({args})", AUDITION.text()?),
            "Event List audition",
        )?;
        Ok(())
    }
}
