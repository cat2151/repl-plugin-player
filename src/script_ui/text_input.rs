use super::{edit_widget, string, Window};
use eframe::egui;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct TextInput {
    draft: String,
    pub(super) submitted: String,
    invalid: bool,
}

fn text_value(input: &Value) -> Result<&str, String> {
    input["value"]
        .as_str()
        .ok_or_else(|| crate::i18n::t("ui_text_value").into())
}

impl TextInput {
    pub(super) fn new(input: &Value) -> Result<Self, String> {
        let value = text_value(input)?.to_owned();
        Ok(Self {
            draft: value.clone(),
            submitted: value,
            invalid: false,
        })
    }

    pub(super) fn render(&self, ui: &mut egui::Ui, window: &Window, widget: &super::Widget) {
        let mut draft = self.draft.clone();
        let response = ui
            .horizontal(|ui| {
                ui.label(&*crate::screen_text::mask(&widget.label));
                ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .id(ui.make_persistent_id(("text", window.revision)))
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        let submit = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if response.changed() || submit {
            edit_widget(window, &widget.id, |widget| {
                if let Some(text) = widget.text.as_mut() {
                    if submit && text.submitted != draft {
                        text.submitted.clone_from(&draft);
                        text.invalid = false;
                    }
                    text.draft = draft;
                }
            });
        }
        if self.invalid && self.draft == self.submitted {
            ui.painter().rect_stroke(
                response.rect,
                ui.visuals().widgets.inactive.corner_radius,
                egui::Stroke::new(1.0, ui.visuals().error_fg_color),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// Ignore feedback for a value that the user has already replaced.
pub(super) fn set_invalid(
    windows: &mut BTreeMap<String, Window>,
    input: &Value,
) -> Result<Value, String> {
    let id = string(input, "id")?;
    let widget_id = string(input, "widget")?;
    let value = text_value(input)?;
    let invalid = input["invalid"]
        .as_bool()
        .ok_or_else(|| crate::i18n::t("ui_type").to_owned())?;
    if let Some(text) = windows
        .get_mut(&id)
        .and_then(|window| {
            window
                .widgets
                .iter_mut()
                .find(|widget| widget.id == widget_id)
        })
        .and_then(|widget| widget.text.as_mut())
        .filter(|text| text.submitted == value)
    {
        text.invalid = invalid;
    }
    Ok(Value::Null)
}
