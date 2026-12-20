//! The Breakbeat pane: the DLL's pane gets every `repl.buffers` buffer and may hand back the
//! name of a WAV buffer to preview, which the app plays to the master, or what to browse
//! for, which the app hands to the script. The rest of the app
//! calls in only through thin entries (ADR 0067).
use super::Editor;
use crate::extension::Extensions;
use eframe::egui;
use repl_extension_api::{Frame, buffers::BuffersPane};
use std::{cell::Cell, sync::Arc, time::Duration};

pub(crate) mod breakbeat_regression;
#[cfg(test)]
mod draw_tests;

/// The buffers as the pane gets them: the store's generation and every buffer by name.
pub(super) struct Buffers<'a> {
    pub generation: u64,
    pub buffers: &'a [(String, Arc<Vec<u8>>)],
    pub previewing: Option<&'a str>,
    /// While the buffers are made again, those not made again yet.
    pub making: Option<&'a [String]>,
}

/// What a frame's click asks of the script.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Asked {
    /// The WAV buffer to preview.
    pub preview: Option<String>,
    /// What to browse for.
    pub browse: Option<String>,
}

impl Editor {
    pub(super) fn breakbeat_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
    ) {
        let ((generation, buffers), making) =
            crate::buffers::with(|store| Ok((store.snapshot(), store.unmade())))
                .unwrap_or_else(|_| ((0, Vec::new()), None));
        let previewing = crate::buffers::preview::previewing();
        let buffers = Buffers {
            generation,
            buffers: &buffers,
            previewing: previewing.as_deref(),
            making: making.as_deref(),
        };
        let asked = ui
            .push_id((name, id), |ui| {
                show(&mut self.extensions, ui, name, frame, buffers)
            })
            .inner;
        if previewing.is_some() || making.is_some() {
            // The frames change when the preview or the making ends.
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        // The same entries as scripts; the preview's also starts the engine it needs. While
        // the buffers are made again a click does not preview.
        let calls = [
            (asked.preview)
                .filter(|_| making.is_none())
                .map(|buffer| format!("repl.buffers.preview({})", serde_json::json!(buffer))),
            asked
                .browse
                .map(|key| format!("repl.buffers.browse({})", serde_json::json!(key))),
        ];
        for code in calls.into_iter().flatten() {
            let result = match self.control.as_mut() {
                None => Err(crate::i18n::t("m061").to_owned()),
                Some(control) => control.eval(&code, "Breakbeat").map(drop),
            };
            if let Err(error) = result {
                self.error("Breakbeat", error);
            }
            ui.ctx().request_repaint();
        }
    }
}

/// Draws the pane `name`; what its click asks of the script.
pub(super) fn show(
    extensions: &mut Extensions,
    ui: &mut egui::Ui,
    name: &str,
    frame: Frame,
    buffers: Buffers,
) -> Asked {
    let preview = Cell::new(None);
    let browse = Cell::new(None);
    let frame = Frame {
        buffers: Some(BuffersPane {
            generation: buffers.generation,
            buffers: buffers.buffers,
            previewing: buffers.previewing,
            making: buffers.making,
            preview: &preview,
            browse: &browse,
        }),
        ..frame
    };
    extensions.show(name, ui, &frame);
    Asked {
        preview: preview.take(),
        browse: browse.take(),
    }
}
