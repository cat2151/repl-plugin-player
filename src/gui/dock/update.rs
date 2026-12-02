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
            if let Some(progress) = crate::recording::preview(snapshot) {
                crate::timeline::projection::project_with_recording(snapshot, &progress)
            } else {
                crate::timeline::projection::project(snapshot)
            }
        });
        let ctx = ui.ctx().clone();
        let windows = crate::script_ui::snapshot();
        self.script_ui.retain(&windows);
        let mut layout = std::mem::take(&mut self.layout);
        layout.sync(&windows);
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
                self.replace_requested_layout(&mut layout);
                self.open_extension_requests(&mut layout);
                self.open_effect_comparisons(&mut layout);
            }
        }
        self.sync_extension_inputs(&layout);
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
