//! The contents of each tile of the main window, drawn into the `Ui` the tile gives.
use super::{Editor, logs};
use crate::{
    control::{Control, TIMELINE_MIDI, TIMELINE_READ},
    timeline,
};
use eframe::egui;
use repl_extension_api::Frame;
use timeline_view::projection::View;

impl Editor {
    /// The Stop button and the script editor.
    pub(super) fn editor_pane(&mut self, ui: &mut egui::Ui, preparing: bool) {
        if preparing {
            ui.disable();
        }
        let ready = self
            .control
            .as_ref()
            .is_some_and(|c| c.ready && !c.stopping)
            && !preparing;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.control.as_ref().is_some_and(|control| control.ready),
                    egui::Button::new(crate::i18n::t("m000")),
                )
                .clicked()
                && let Some(control) = &mut self.control
                && let Err(error) = control.stop("GUI Stop")
            {
                self.error(crate::i18n::t("m000"), error);
            }
            if ready {
                ui.label(crate::i18n::t("m044"));
            }
        });
        self.startup.focus_editor(ui);
        if let Some(request) = self.script_editor.show(ui, &mut self.code, ready) {
            self.run(ui.ctx(), request);
        }
    }

    /// Results, errors, the way back to the installer, the run count and the load of each track.
    pub(super) fn main_pane(
        &mut self,
        ui: &mut egui::Ui,
        preparing: bool,
        projected: Option<&View>,
    ) {
        if preparing {
            ui.disable();
        }
        let mask = crate::screen_text::mask;
        for error in &self.config_errors {
            ui.colored_label(egui::Color32::LIGHT_RED, &*mask(error));
        }
        if let Some(file) = self.layout_file.as_ref().filter(|f| !f.error.is_empty()) {
            ui.colored_label(egui::Color32::LIGHT_RED, &*mask(&file.error));
        }
        let missing = self.control.as_ref().is_some_and(|c| c.missing_surge);
        if self.installer.buttons(ui, missing) {
            self.rescan_surge();
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &*mask(&self.error));
        }
        // The default minimum height would push the last rows out of a low pane.
        egui::ScrollArea::both()
            .id_salt("execution_meters")
            .auto_shrink(false)
            .min_scrolled_height(0.0)
            .show(ui, |ui| {
                self.performance.show(
                    ui,
                    self.control.as_ref().map(|control| control.log.execution),
                    projected.filter(|_| self.settings.track_load),
                );
            });
    }

    /// The timeline, its read error, or the wait for the first read.
    pub(super) fn timeline_pane(
        &self,
        ui: &mut egui::Ui,
        preparing: bool,
        projected: Option<&View>,
    ) {
        if preparing {
            ui.disable();
        }
        let mask = crate::screen_text::mask;
        if !self.timeline_error.is_empty() {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                &*mask(&crate::i18n::render(
                    "f003",
                    &[("arg0", self.timeline_error.to_string())],
                )),
            );
        } else if let Some(projected) = projected {
            timeline::show(ui, projected);
        } else {
            ui.heading(crate::i18n::t("m002"));
            ui.label(crate::i18n::t("m003"));
        }
    }

    pub(super) fn scope_pane(&mut self, ui: &mut egui::Ui) {
        let ready = self
            .control
            .as_ref()
            .is_some_and(|control| control.ready && !control.stopping)
            && !self.snippet_execution.is_pending();
        let mut cycle = None;
        ui.horizontal(|ui| {
            for (symbol, command) in [
                ("◀", "include('builtin/lib/scope.js').cycleTrack(-1)"),
                ("▶", "include('builtin/lib/scope.js').cycleTrack(1)"),
            ] {
                if ui.add_enabled(ready, egui::Button::new(symbol)).clicked() {
                    cycle = Some(command);
                }
            }
            if let Some(snapshot) = &self.timeline
                && let Some(target) = snapshot.light["scopeTarget"].as_i64().filter(|id| *id >= 0)
                && let Some(track) = snapshot.light["tracks"].as_array().and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track["nodes"].as_array().is_some_and(|nodes| {
                            nodes
                                .iter()
                                .any(|node| node["instanceId"].as_i64() == Some(target))
                        })
                    })
                })
                && let Some(id) = track["trackId"].as_str()
            {
                ui.monospace(id);
            }
        });
        if let (Some(command), Some(control)) = (cycle, &mut self.control) {
            if let Err(error) = control.eval(command, "Oscilloscope track") {
                self.error("Oscilloscope track", error);
            }
            self.refresh_timeline();
        }
        crate::scope_ui::show(ui, self.control.as_ref().and_then(Control::scope));
    }

    pub(super) fn extension_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        notes: &[u8],
        view: Option<&View>,
    ) {
        let frame = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: notes,
            range: view.and_then(View::pitch_range),
            language: crate::i18n::language(),
            audio: None,
            clips: None,
            tracks: None,
            signal_graph: None,
            voicevox: None,
            buffers: None,
            audio_comparison: None,
        };
        if name == crate::extension::VOICEVOX {
            self.voicevox_pane(ui, name, id, frame);
            return;
        }
        if name == crate::extension::BREAKBEAT {
            self.breakbeat_pane(ui, name, id, frame);
            return;
        }
        if name == crate::extension::SIGNAL_GRAPH {
            self.signal_graph_pane(ui, name, id, frame, view);
            return;
        }
        if self.extensions.uses_tracks(name) {
            self.tracks_pane(ui, name, id, frame, view);
            return;
        }
        if self.extensions.uses_clips(name) {
            self.clip_pane(ui, name, id, frame, view);
            return;
        }
        if name == crate::extension::PATTERN_SEQUENCER {
            self.pattern_sequencer_pane(ui, name, id, frame, view);
            return;
        }
        if self.extensions.uses_step_sequencer(name) {
            self.step_sequencer_pane(ui, name, id, frame, view);
            return;
        }
        if self.extensions.uses_pattern_song(name) {
            self.pattern_song_pane(ui, name, id, frame, view);
            return;
        }
        if crate::extension::EFFECT_COMPARISONS.contains(&name) {
            self.audio_comparison_pane(ui, name, id, frame);
            return;
        }
        if !self.extensions.uses_audio(name) {
            self.extensions.show(name, ui, &frame);
            return;
        }
        self.audio_pane(ui, name, id, frame, view);
    }

    pub(super) fn log_pane(&mut self, ui: &mut egui::Ui) {
        if logs::show(ui, &self.log_path).is_err() {
            self.error = crate::i18n::t("log_directory_open_error").into();
        }
    }

    pub(super) fn reference_pane(&self, ui: &mut egui::Ui) {
        if let Some(snapshot) = &self.timeline {
            egui::CollapsingHeader::new(crate::i18n::t("m042"))
                .id_salt("timeline_raw")
                .show(ui, |ui| {
                    egui::ScrollArea::both().max_height(200.0).show(ui, |ui| {
                        ui.monospace(
                            serde_json::to_string_pretty(&snapshot.to_value()).unwrap_or_default(),
                        );
                    });
                });
        }
        egui::CollapsingHeader::new(crate::i18n::t("m004"))
            .id_salt("m004")
            .show(ui, |ui| {
                egui::ScrollArea::both().max_height(190.0).show(ui, |ui| {
                    for source in [&TIMELINE_READ, &TIMELINE_MIDI] {
                        ui.monospace(crate::snippets::localize_builtin(
                            &source
                                .text()
                                .map(str::to_owned)
                                .unwrap_or_else(|error| error),
                        ));
                    }
                });
            });
        egui::CollapsingHeader::new(crate::i18n::t("m005"))
            .id_salt("m005")
            .show(ui, |ui| {
                if let Some(control) = &self.control {
                    ui.monospace(control.stop_script());
                }
            });
        egui::CollapsingHeader::new(crate::i18n::t("m006"))
            .id_salt("m006")
            .show(ui, |ui| {
                ui.monospace("include('builtin/lib/plugins.js').instrumentOn(0)");
                ui.label(crate::i18n::t("comment_13"));
            });
    }
}
