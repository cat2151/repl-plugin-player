//! UI-thread aggregation of engine timings; no work is added to the audio callback.
use eframe::egui;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};
use timeline_view::projection::View;

const WINDOW: Duration = Duration::from_millis(500);
/// The share of the buffer length from which a load is dangerous: the engine discards a
/// block whose parallel tracks are not done by then.
const DANGER: f64 = 0.8;
/// The engine's track number for the mix and master stage.
const MASTER: i64 = -1;
const STAGE_TRACK: f64 = 1.0;
const STAGE_MASTER: f64 = 3.0;

mod drawn;
mod meters;
pub(crate) mod regression;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Load {
    ms: f64,
    budget_ms: f64,
    /// The largest share of the buffer length one block took.
    max: f64,
    /// Still processing when the engine discarded a block.
    late: bool,
}

impl Load {
    fn avg(&self) -> f64 {
        if self.budget_ms > 0.0 {
            self.ms / self.budget_ms
        } else {
            0.0
        }
    }

    fn is_dangerous(&self) -> bool {
        self.late || self.max >= DANGER
    }

    fn add(&mut self, ms: f64, budget_ms: f64) {
        self.ms += ms;
        self.budget_ms += budget_ms;
        self.max = self.max.max(ms / budget_ms);
    }

    fn merge(&mut self, other: &Self) {
        self.ms += other.ms;
        self.budget_ms += other.budget_ms;
        self.max = self.max.max(other.max);
        self.late |= other.late;
    }
}

/// Loads by the engine's track number.
type Loads = HashMap<i64, Load>;

#[derive(Default)]
pub(super) struct Performance {
    batches: VecDeque<(Instant, Loads)>,
    recorded: Option<Instant>,
    /// The `block` and `completed` of the last `lateBatch`: the host returns the same one
    /// until the next block is late.
    late: Option<(f64, bool)>,
    execution_width: usize,
}

fn budget_ms(timing: &Value) -> Option<f64> {
    let budget = timing["frames"].as_f64()? * 1000.0 / timing["sampleRate"].as_f64()?;
    (budget.is_finite() && budget > 0.0).then_some(budget)
}

fn duration_ms(timing: &Value) -> Option<f64> {
    (timing["durationMs"].as_f64()).filter(|ms| ms.is_finite() && *ms >= 0.0)
}

impl super::Editor {
    /// Adds a periodic observation to the loads while the settings show them.
    pub(super) fn record_load(&mut self, observation: &Value) {
        if self.settings.track_load {
            self.performance.record(observation, Instant::now());
        }
    }
}

impl Performance {
    fn record(&mut self, observation: &Value, now: Instant) {
        // What the first observation after a pause carries may be as old as the pause.
        let recent = self
            .recorded
            .replace(now)
            .is_some_and(|time| now.duration_since(time) < WINDOW);
        let mut loads = Loads::default();
        for timing in observation["processingTimings"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let track = match timing["stage"].as_f64() {
                Some(STAGE_TRACK) => timing["track"].as_f64().map(|track| track as i64),
                Some(STAGE_MASTER) => Some(MASTER),
                _ => None,
            };
            if let (Some(track), Some(ms), Some(budget)) =
                (track, duration_ms(timing), budget_ms(timing))
            {
                loads.entry(track).or_default().add(ms, budget);
            }
        }
        self.record_late(&observation["lateBatch"], &mut loads);
        if recent {
            self.batches.push_back((now, loads));
        }
        self.expire(now);
    }

    /// Adds the tracks of a discarded block, which has no track timings.
    fn record_late(&mut self, batch: &Value, loads: &mut Loads) {
        let (Some(block), Some(completed), Some(budget)) = (
            batch["block"].as_f64(),
            batch["completed"].as_bool(),
            budget_ms(batch),
        ) else {
            return;
        };
        let previous = self.late.replace((block, completed));
        let seen = previous.is_some_and(|(previous, _)| previous == block);
        if seen && previous.is_some_and(|(_, done)| done || !completed) {
            return;
        }
        for track in batch["tracks"].as_array().into_iter().flatten() {
            let (Some(index), Some(ms)) = (track["track"].as_f64(), duration_ms(track)) else {
                continue;
            };
            let load = loads.entry(index as i64).or_default();
            if seen {
                load.max = load.max.max(ms / budget);
            } else {
                load.add(ms, budget);
            }
            load.late |= track["late"] == true;
        }
    }

    fn expire(&mut self, now: Instant) {
        while self
            .batches
            .front()
            .is_some_and(|(time, _)| now.duration_since(*time) >= WINDOW)
        {
            self.batches.pop_front();
        }
    }

    fn totals(&mut self, now: Instant) -> Loads {
        self.expire(now);
        let mut total = Loads::default();
        for (track, load) in self.batches.iter().flat_map(|(_, loads)| loads) {
            total.entry(*track).or_default().merge(load);
        }
        total
    }

    /// The run count, then a bar for each track of `view` that is not empty and for the
    /// master.
    pub fn show(&mut self, ui: &mut egui::Ui, execution: Option<u64>, view: Option<&View>) {
        let execution = execution.map_or_else(|| "—".into(), |n| n.to_string());
        self.execution_width = self.execution_width.max(6).max(execution.len());
        let execution = format!("{execution:>width$}", width = self.execution_width);
        ui.add(
            egui::Label::new(
                egui::RichText::new(crate::i18n::render("f001", &[("arg0", execution)]))
                    .monospace(),
            )
            .extend(),
        );
        let Some(view) = view else {
            return;
        };
        let loads = self.totals(Instant::now());
        let tracks = (view.tracks.iter())
            .filter(|track| !track.is_empty())
            .map(|track| {
                let name = super::clip_panes::track_label(track.index);
                (track.index as i64, name)
            });
        egui::Grid::new("track_loads").show(ui, |ui| {
            for (track, name) in tracks.chain([(MASTER, "Master".into())]) {
                ui.add(egui::Label::new(name).extend());
                meters::bar(ui, loads.get(&track));
                ui.end_row();
            }
        });
    }
}
