//! The strip above the regions: what plays, and the controls that are none of the regions.
use super::gain_meter;
use eframe::egui;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Header {
    checkbox: String,
    pub(super) checked: bool,
    button: Option<String>,
    #[serde(default)]
    pub(super) title: String,
    #[serde(default, rename = "padGainMeter")]
    pad_gain_meter: bool,
    #[serde(skip)]
    pub(super) pad_gain_instance: Option<i32>,
}

impl Header {
    /// Whether the button was clicked.
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, accepts_input: bool) -> bool {
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.add_enabled(
                    accepts_input,
                    egui::Checkbox::new(&mut self.checked, &self.checkbox),
                );
                if self.pad_gain_meter {
                    gain_meter::draw(ui, self.checked, self.pad_gain_instance);
                }
                if let Some(text) = &self.button {
                    clicked = ui
                        .add_enabled(accepts_input, egui::Button::new(text))
                        .clicked();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let title = crate::screen_text::mask(&self.title);
                    ui.add(egui::Label::new(&*title).truncate());
                });
            });
        });
        clicked
    }
}
