use super::{float::WindowAction, Editor, Panes};
use eframe::egui;

impl Editor {
    /// Every pane, in the tree or in its own window; `preparing` disables the editor and
    /// the sections.
    pub(in crate::gui) fn dock(&mut self, ui: &mut egui::Ui, preparing: bool, closing: bool) {
        let notes = self
            .control
            .as_ref()
            .filter(|control| control.ready)
            .and_then(|control| control.read_notes().ok())
            .unwrap_or_default();
        let projected = self.timeline.as_ref().map(|snapshot| {
            let progress = crate::recording::preview(&snapshot.light);
            self.projected.take(snapshot, progress.as_ref())
        });
        let mascot_shown = self.layout.has_extension_pane(crate::extension::MASCOT);
        self.mascot_playback.update(
            !closing && mascot_shown,
            projected.as_ref(),
            self.timeline_at,
        );
        if let Some(graph) = &mut self.signal_graph {
            graph.input_singers = if mascot_shown {
                self.mascot_playback.input_singers(projected.as_ref())
            } else {
                Default::default()
            };
        }
        let ctx = ui.ctx().clone();
        let windows = crate::script_ui::snapshot();
        self.script_ui.retain(&windows);
        let mut layout = std::mem::take(&mut self.layout);
        layout.sync(&windows);
        // The snippets list is drawn in the editor, so the keys that reveal it open it
        // again once it was closed.
        if self.pane_collapse.revealing_editor() && !layout.has_pane(&super::Pane::Editor) {
            layout.show_pane("editor");
        }
        self.prepare_scope_displays();
        let labels = self.labels(&layout);
        let previewing = self.layout_picker.active();
        let mut folded_tabs = std::mem::take(&mut layout.folded_tabs);
        let mut panes = Panes {
            editor: self,
            preparing,
            notes,
            projected,
            windows,
            labels,
            touched: None,
            float: None,
            in_window: false,
            folded_tabs: &mut folded_tabs,
            collapse: super::collapse::Frame::default(),
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                if previewing {
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                layout.area = Some(ui.max_rect());
                panes.draw_tree(&mut layout.tree, ui, !closing);
            });
        let window_actions = if std::mem::take(&mut layout.switched) {
            layout.move_main(&ctx);
            vec![]
        } else {
            let fresh = std::mem::take(&mut layout.fresh);
            panes.windows(&ctx, &mut layout, &fresh)
        };
        layout.see_main(&ctx);
        let (touched, float) = (panes.touched, panes.float);
        if let Some(view) = panes.projected.take() {
            self.projected.put(view);
        }
        layout.folded_tabs = folded_tabs;
        if let Some(tile) = touched {
            layout.touch(tile);
        }
        if let Some(tile) = float {
            layout.float(tile);
        }
        for action in window_actions {
            match action {
                WindowAction::Dock(id) => layout.dock_window(id),
                WindowAction::CloseEffectDiff(id) => layout.close_effect_diff_window(id, &ctx),
            }
        }
        crate::script_ui::surface::finish_frame();
        let mut polled = None;
        if !previewing {
            polled = self
                .layout_file
                .as_mut()
                .and_then(|file| file.poll(&mut layout));
            if polled == Some(true) {
                self.load_input_places(self.inputs_from_source(&layout));
            }
            if !closing {
                if crate::script_ui::take_close_all_panes() {
                    layout.close_all_panes();
                }
                self.replace_requested_layout(&mut layout);
                // The audition clip is there before a step sequencer opened with it selects.
                self.replace_requested_pattern_song();
                if crate::script_ui::take_pattern_song_play() {
                    self.play_song(1);
                }
                self.open_extension_requests(&mut layout);
                if let Some(name) = crate::script_ui::take_shown_pane() {
                    layout.show_pane(&name);
                }
                self.open_effect_comparisons(&mut layout);
            }
        }
        self.sync_extension_inputs(&layout);
        self.stop_due_audition();
        self.stop_due_playback();
        crate::script_ui::set_extension_panes(layout.extension_instances());
        if !previewing {
            if self.uses_auto_layout() {
                layout.inputs = Some(self.input_places(&layout));
                if let Some(file) = self.layout_file.as_mut().filter(|_| polled.is_some()) {
                    file.save(&layout);
                }
            } else {
                self.save_pane_inputs(&layout);
            }
        }
        self.layout = layout;
    }
}
