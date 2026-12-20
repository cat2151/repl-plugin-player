//! The input a script gives a pane it opens (`openExtension`, `replaceLayout`), by view.
use super::{ExtensionInput, identifier, render, string, t};
use crate::graph_scopes::Input as ScopeInput;
use repl_extension_api::audio::{Direction, Endpoint};
use serde_json::Value;

pub(super) fn extension_input(view: &str, input: &Value) -> Result<Option<ExtensionInput>, String> {
    if input.is_null() {
        return Ok(None);
    }
    match view {
        "builtin/scope" | "builtin/spectrum" | "builtin/lissajous" | "builtin/spectrogram" => {
            scope_input(input).map(|input| Some(ExtensionInput::Scope(input)))
        }
        "builtin/note-flow" | crate::extension::EVENT_LIST => {
            Ok(Some(ExtensionInput::Track(string(input, "trackId")?)))
        }
        crate::extension::STEP_SEQUENCER => Ok(Some(ExtensionInput::StepSequencer {
            track: string(input, "trackId")?,
            measure: match &input["measure"] {
                Value::Null => None,
                measure => Some(
                    (measure.as_u64())
                        .filter(|m| (1..=u64::from(u32::MAX)).contains(m))
                        .ok_or_else(|| render("ui_integer", &[("key", "measure".into())]))?
                        as u32,
                ),
            },
            notes: input["notes"].clone(),
        })),
        view if crate::extension::EFFECT_COMPARISONS.contains(&view) => {
            Ok(Some(ExtensionInput::Comparison([
                audio_endpoint(&input["pre"])?,
                audio_endpoint(&input["post"])?,
            ])))
        }
        _ => Err(t("ui_extension_input").into()),
    }
}

fn scope_input(input: &Value) -> Result<ScopeInput, String> {
    Ok(ScopeInput {
        endpoint: audio_endpoint(input)?,
        midi_node_id: input
            .get("midiNodeId")
            .map(|_| string(input, "midiNodeId"))
            .transpose()?,
    })
}

fn audio_endpoint(input: &Value) -> Result<Endpoint, String> {
    let direction = match input["direction"].as_str() {
        Some("input") => Direction::Input,
        Some("output") => Direction::Output,
        _ => return Err(t("ui_scope_direction").into()),
    };
    let bus = identifier(input, "bus")? as u32;
    let node_id = if input["nodeId"].is_null() && direction == Direction::Output && bus == 0 {
        None
    } else {
        Some(string(input, "nodeId")?)
    };
    Ok(Endpoint {
        track_id: string(input, "trackId")?,
        node_id,
        direction,
        bus,
    })
}
