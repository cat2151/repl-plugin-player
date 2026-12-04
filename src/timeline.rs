mod audio;
mod clock;
mod events;
mod lanes;
mod notes;
mod paint;
mod plugin_names;
pub(crate) mod projection;
pub(crate) mod regression;
mod sequence_clip;
pub(crate) mod snapshot;

pub use snapshot::Snapshot;

use eframe::egui;
use serde_json::{json, Value};

const RECORDING_COLOR: egui::Color32 = egui::Color32::from_rgb(242, 73, 85);

/// Resolve a measure and offsets in quarter notes against the same map as the timeline.
pub(crate) fn measure_timing(input: &Value) -> Result<Value, String> {
    let measure = projection::number(&input["measure"], 0.0);
    if !(1.0..=f64::from(u32::MAX)).contains(&measure) || measure.fract() != 0.0 {
        return Err("Expected a positive measure number".into());
    }
    let view = projection::project(&input["snapshot"]);
    let signatures: Vec<_> = view
        .signatures
        .iter()
        .map(|s| step_sequencer::Signature {
            start: s.start,
            numerator: s.numerator,
            denominator: s.denominator,
        })
        .collect();
    let grid = step_sequencer::Grid::new(
        &signatures,
        step_sequencer::Clip {
            start: 0.0,
            end: 0,
            ticks_per_beat: 1.0,
        },
    );
    let beat = grid.start_beat(measure as u32);
    let seconds = view.seconds(beat);
    let offsets = input["beatOffsets"]
        .as_array()
        .ok_or("Expected beat offsets")?;
    let times = offsets
        .iter()
        .map(|offset| {
            offset
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(|offset| view.seconds(beat + offset) - seconds)
                .ok_or("Invalid beat offset")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"startSeconds": seconds, "offsetSeconds": times}))
}

pub fn show(ui: &mut egui::Ui, view: &projection::View) {
    paint::show(ui, view);
}
