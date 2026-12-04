//! The one-line field drawn over the cell being typed into. `Enter` takes a value that reads,
//! `Escape` or focus elsewhere drops the field; a text that reads as no value has a red frame.
use super::cell_edit::{self, Column, Value};
use super::meter::Meter;
use eframe::egui::{self, Color32, FontId, Rect, Stroke, StrokeKind};

/// The frame of a field whose text reads as no value.
pub const INVALID: Color32 = Color32::from_rgb(0xe0, 0x30, 0x30);

#[derive(Clone, Debug)]
pub struct Field {
    pub column: Column,
    pub row: usize,
    pub text: String,
    /// Not drawn yet: it takes focus once drawn, after the key that opened it has passed.
    opened: bool,
}

pub enum Outcome {
    Typing,
    /// The value taken, or none when the field was dropped.
    Done(Option<Value>),
}

impl Field {
    pub fn new(column: Column, row: usize) -> Self {
        Self {
            column,
            row,
            text: String::new(),
            opened: true,
        }
    }

    /// Whether the field has been drawn and could have taken focus.
    pub fn shown(&self) -> bool {
        !self.opened
    }

    /// Draws the field over `rect` with the widget `id`.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        id: egui::Id,
        font: FontId,
        meter: &Meter,
    ) -> Outcome {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let edit = egui::TextEdit::singleline(&mut self.text)
            .id(id)
            .font(font)
            .desired_width(rect.width())
            .margin(egui::Margin::ZERO);
        let response = child.add(edit);
        let value = cell_edit::parse(self.column, &self.text, meter);
        if value.is_none() && !self.text.trim().is_empty() {
            let stroke = Stroke::new(1.5, INVALID);
            ui.painter()
                .rect_stroke(response.rect, 0.0, stroke, StrokeKind::Outside);
        }
        if std::mem::take(&mut self.opened) {
            response.request_focus();
            return Outcome::Typing;
        }
        if !response.lost_focus() {
            return match response.has_focus() {
                true => Outcome::Typing,
                false => Outcome::Done(None),
            };
        }
        if !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            return Outcome::Done(None);
        }
        match value {
            Some(value) => Outcome::Done(Some(value)),
            None => {
                response.request_focus();
                Outcome::Typing
            }
        }
    }
}
