use super::string;
use crate::i18n::t;
use eframe::egui;
use serde_json::{json, Value};

struct Choice {
    label: String,
    options: Vec<String>,
    value: usize,
    segmented: bool,
}

pub(super) struct Choices {
    fields: Vec<Choice>,
    action: Option<&'static str>,
    focus: Option<Option<egui::Id>>,
}

impl Choices {
    fn new(input: &Value) -> Result<Self, String> {
        let fields = input["fields"]
            .as_array()
            .filter(|fields| !fields.is_empty() && fields.len() <= 8)
            .ok_or(t("ui_widgets"))?;
        let fields = fields
            .iter()
            .map(|field| {
                let (options, value) = options(field)?;
                Ok(Choice {
                    label: string(field, "label")?,
                    options,
                    value,
                    segmented: field["segmented"] == true,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            fields,
            action: None,
            focus: None,
        })
    }
}

/// The `options` of a choice and the index of its selected `value`.
pub(super) fn options(field: &Value) -> Result<(Vec<String>, usize), String> {
    let options = field["options"]
        .as_array()
        .filter(|values| !values.is_empty() && values.len() <= 32)
        .ok_or(t("ui_widgets"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|text| !text.is_empty() && text.len() <= 4096)
                .map(str::to_owned)
                .ok_or(t("ui_widgets"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let value = field["value"]
        .as_u64()
        .and_then(|value| usize::try_from(value).ok())
        .filter(|&value| value < options.len())
        .ok_or(t("ui_widgets"))?;
    Ok((options, value))
}

/// Steps `value` through `count` options by the mouse wheel over a closed dropdown.
/// The vertical scroll over it is the dropdown's, so a scroll area around it stays put.
pub(super) fn scroll_choice(response: &egui::Response, value: &mut usize, count: usize) {
    if !response.enabled() || !response.container_hovered() {
        return;
    }
    response
        .ctx
        .input_mut(|input| input.smooth_scroll_delta.y = 0.0);
    let previous = *value;
    response.ctx.input(|input| {
        for event in &input.events {
            if let egui::Event::MouseWheel {
                delta,
                source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                ..
            } = event
            {
                if delta.y > 0.0 {
                    *value = value.saturating_sub(1);
                } else if delta.y < 0.0 {
                    *value = (*value + 1).min(count - 1);
                }
            }
        }
    });
    if *value != previous {
        response.ctx.request_repaint();
    }
}

pub(super) fn dispatch(
    slot: &mut Option<Choices>,
    api: &str,
    input: &Value,
) -> Result<Value, String> {
    match api {
        "ui.choices.open" => {
            if slot.is_some() {
                return Err(t("ui_limit").into());
            }
            *slot = Some(Choices::new(input)?);
            Ok(Value::Null)
        }
        "ui.choices.poll" => Ok(slot.as_ref().map_or(Value::Null, |choices| {
            let values: Vec<_> = choices.fields.iter().map(|field| field.value).collect();
            json!({"values": values, "action": choices.action})
        })),
        "ui.choices.close" => {
            if let Some(choices) = slot {
                choices.action = Some("close");
            }
            // Keep the previous focus until the next egui frame.
            Ok(Value::Null)
        }
        _ => Err(t("ui_type").into()),
    }
}

pub(crate) fn active() -> bool {
    super::REGISTRY.with_borrow(|registry| registry.choices.is_some())
}

pub(crate) fn show(ctx: &egui::Context) {
    super::REGISTRY.with_borrow_mut(|registry| {
        let Some(choices) = &mut registry.choices else {
            return;
        };
        if choices.action == Some("close") {
            if let Some(Some(id)) = choices.focus {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
            registry.choices = None;
            return;
        }
        let first_frame = choices.focus.is_none();
        if first_frame {
            choices.focus = Some(ctx.memory(|memory| memory.focused()));
        }
        let mask = crate::screen_text::mask;
        let modal = egui::Modal::new(egui::Id::unique("script_choices")).show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.add_enabled_ui(choices.action.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (index, field) in choices.fields.iter_mut().enumerate() {
                        if field.segmented {
                            ui.add(egui::Separator::default().vertical());
                            for (value, option) in field.options.iter().enumerate() {
                                ui.selectable_value(&mut field.value, value, &*mask(option));
                            }
                        } else {
                            ui.label(&*mask(&field.label));
                            let combo = egui::ComboBox::from_id_salt(index)
                                .selected_text(&*mask(&field.options[field.value]))
                                .show_ui(ui, |ui| {
                                    for (value, option) in field.options.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut field.value,
                                            value,
                                            &*mask(option),
                                        );
                                    }
                                });
                            if combo.inner.is_none() {
                                scroll_choice(
                                    &combo.response,
                                    &mut field.value,
                                    field.options.len(),
                                );
                            }
                            if first_frame && index == 0 {
                                combo.response.request_focus();
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("choice_apply")).clicked() {
                        choices.action = Some("apply");
                    }
                    if ui.button(t("choice_cancel")).clicked() {
                        choices.action = Some("cancel");
                    }
                });
            });
        });
        if choices.action.is_none() && modal.should_close() {
            choices.action = Some("cancel");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn wheel_changes_the_hovered_closed_dropdown() {
        super::super::enable(true);
        let ctx = egui::Context::default();
        let frame = |events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| show(ui.ctx()),
            )
            .drop_without_applying_deltas();
        };
        let wheel = |y| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let poll = || super::super::dispatch("ui.choices.poll", &Value::Null).unwrap();
        super::super::dispatch(
            "ui.choices.open",
            &json!({"fields": [
                {"label": "Root", "options": ["C", "D", "E"], "value": 1},
                {"label": "Scale", "options": ["Major", "Minor"], "value": 0}
            ]}),
        )
        .unwrap();
        frame(vec![]);
        frame(vec![]);
        frame(vec![]);
        let id = ctx.memory(|memory| memory.focused()).unwrap();
        let center = ctx.read_response(id).unwrap().rect.center();
        frame(vec![Event::PointerMoved(center), wheel(-1.0)]);
        assert_eq!(
            poll(),
            json!({"values": [2, 0], "action": null}),
            "pointer at {center:?}, dropdown response: {:?}",
            ctx.read_response(id)
        );
        assert!(!egui::ComboBox::is_open(&ctx, id));
        frame(vec![wheel(-1.0)]);
        assert_eq!(poll()["values"], json!([2, 0]));
        frame(vec![wheel(1.0), wheel(1.0)]);
        assert_eq!(poll()["values"], json!([0, 0]));
        frame(vec![wheel(1.0)]);
        assert_eq!(poll()["values"], json!([0, 0]));
        frame(vec![Event::PointerMoved(egui::Pos2::ZERO), wheel(-1.0)]);
        assert_eq!(poll()["values"], json!([0, 0]));
    }

    #[test]
    fn escape_reports_cancellation_and_returns_focus_after_cleanup() {
        super::super::enable(true);
        let ctx = egui::Context::default();
        let editor = egui::Id::unique("editor_under_choices");
        let mut buffer = String::new();
        let frame = |events, buffer: &mut String| {
            let output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.add(egui::TextEdit::singleline(buffer).id(editor));
                    });
                    show(ui.ctx());
                },
            );
            output.drop_without_applying_deltas();
        };
        frame(vec![], &mut buffer);
        ctx.memory_mut(|memory| memory.request_focus(editor));
        super::super::dispatch(
            "ui.choices.open",
            &json!({
                "fields": [{"label": "Root", "options": ["C", "A"], "value": 1}]
            }),
        )
        .unwrap();
        frame(vec![], &mut buffer);
        frame(
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut buffer,
        );
        assert_eq!(
            super::super::dispatch("ui.choices.poll", &Value::Null).unwrap(),
            json!({"values": [1], "action": "cancel"}),
        );
        super::super::dispatch("ui.choices.close", &Value::Null).unwrap();
        frame(vec![], &mut buffer);
        assert!(!active());
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(editor));
    }
}
