//! The row above the grid: the track, the measure, the loop's measures, Loop, Solo and the
//! row sets. Each control's hover names its keys.
use super::push;
use eframe::egui;
use repl_extension_api::step_sequencer::{Action, RowSet, StepSequencerPane};

pub fn show(ui: &mut egui::Ui, pane: &StepSequencerPane, language: &str) {
    ui.horizontal_wrapped(|ui| {
        track(ui, pane, language);
        let keys = pane.keys;
        let previous = ui.add_enabled(pane.previous_page, egui::Button::new("◀"));
        if previous.on_hover_text(keys.previous).clicked() {
            push(pane, Action::Page { next: false });
        }
        ui.label(pane.measure.to_string());
        let next = ui.add_enabled(pane.next_page, egui::Button::new("▶"));
        if next.on_hover_text(keys.next).clicked() {
            push(pane, Action::Page { next: true });
        }
        for (end, label, number, hint) in [
            (false, "A", pane.first, keys.first),
            (true, "B", pane.last, keys.last),
        ] {
            ui.label(label);
            let response = ui.button(format!("meas. {number}")).on_hover_text(hint);
            if let Some(delta) = wheel(ui, &response) {
                push(pane, Action::Boundary { end, delta });
            }
        }
        if ui
            .selectable_label(pane.looping, "Loop")
            .on_hover_text(keys.looping)
            .clicked()
        {
            push(pane, Action::Loop);
        }
        let solo = egui::Button::selectable(pane.solo, "Solo");
        if (ui.add_enabled(pane.looping, solo))
            .on_hover_text(keys.solo)
            .clicked()
        {
            push(pane, Action::Solo);
        }
        for set in RowSet::ALL {
            let button = egui::Button::selectable(Some(set) == pane.rows, set.label());
            if ui
                .add_enabled(pane.rows.is_some(), button)
                .on_hover_text(keys.rows)
                .clicked()
            {
                push(pane, Action::Rows(set));
            }
        }
    });
}

/// The track the pane edits, as Note Flow picks one.
fn track(ui: &mut egui::Ui, pane: &StepSequencerPane, language: &str) {
    let mut selected = pane.selected.get();
    let none = if language == "ja" {
        "トラックを選択"
    } else {
        "Select track"
    };
    let label = selected.map_or(none, |index| pane.tracks[index].label.as_str());
    egui::ComboBox::from_id_salt("step-sequencer-track")
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (index, track) in pane.tracks.iter().enumerate() {
                ui.selectable_value(&mut selected, Some(index), &track.label);
            }
        });
    pane.selected.set(selected);
}

/// One measure up or down for a wheel turn over the button.
fn wheel(ui: &mut egui::Ui, response: &egui::Response) -> Option<i32> {
    if !response.hovered() {
        return None;
    }
    let delta: f32 = ui.input(|input| {
        let wheel = |event: &egui::Event| match event {
            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
            _ => None,
        };
        input.events.iter().filter_map(wheel).sum()
    });
    if delta == 0.0 {
        return None;
    }
    ui.input_mut(|input| input.smooth_scroll_delta.y = 0.0);
    Some(if delta > 0.0 { 1 } else { -1 })
}
