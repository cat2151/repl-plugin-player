use super::{extension_input, render, string, t, ExtensionRequest, REGISTRY};
use serde_json::{json, Value};

pub(crate) enum ExtensionAction {
    Open(ExtensionRequest),
    Close {
        view: String,
        instance: Option<String>,
    },
}

#[derive(Default)]
pub(super) struct State {
    panes: Vec<(String, Option<String>)>,
    actions: Vec<ExtensionAction>,
}

impl State {
    pub(super) fn dispatch(
        &mut self,
        api: &str,
        input: &Value,
        enabled: &[String],
    ) -> Result<Value, String> {
        if api == "ui.listExtensionPanes" {
            return Ok(Value::Array(
                self.panes
                    .iter()
                    .map(|(view, instance)| {
                        let closable =
                            crate::extension::is_pane_closable(view, instance.as_deref());
                        json!({ "view": view, "instance": instance, "closable": closable })
                    })
                    .collect(),
            ));
        }
        let view = string(input, "view")?;
        let action = match api {
            "ui.openExtension" => {
                let instance = named_instance(input)?;
                if !enabled.contains(&view) {
                    let label = crate::extension::settings_label(&view);
                    return Err(render("ui_extension_disabled", &[("view", label.into())]));
                }
                let input = extension_input(&view, &input["input"])?;
                ExtensionAction::Open(ExtensionRequest {
                    view,
                    instance,
                    input,
                })
            }
            "ui.closeExtension" => ExtensionAction::Close {
                view,
                instance: match input.get("instance") {
                    Some(Value::Null) => None,
                    _ => Some(named_instance(input)?),
                },
            },
            _ => return Err(t("ui_type").into()),
        };
        self.actions.push(action);
        Ok(Value::Null)
    }
}

fn named_instance(input: &Value) -> Result<String, String> {
    let instance = string(input, "instance")?;
    if instance.trim().is_empty() {
        return Err(render("ui_string", &[("key", "instance".into())]));
    }
    Ok(instance)
}

pub(crate) fn set_extension_panes<'a>(panes: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) {
    REGISTRY.with_borrow_mut(|registry| {
        let snapshot = &mut registry.extension_panes.panes;
        snapshot.clear();
        snapshot.extend(
            panes
                .into_iter()
                .map(|(view, instance)| (view.into(), instance.map(str::to_owned))),
        );
        snapshot.sort_unstable();
    });
}

pub(crate) fn take_extension_actions() -> Vec<ExtensionAction> {
    REGISTRY.with_borrow_mut(|registry| std::mem::take(&mut registry.extension_panes.actions))
}
