//! The track as `repl.stepSequencer` read it for one call: its MIDI clips laid on the
//! timeline's measures, the transport, and the master tempo and signatures.
use crate::timeline::projection::{self, View};
use ::step_sequencer as seq;
use serde_json::Value;

pub struct Clip {
    pub id: String,
    pub grid: seq::Grid,
    pub events: Vec<seq::Event>,
}

pub struct Context {
    pub track_id: String,
    pub view: View,
    pub sample_rate: f64,
    /// The MIDI clips of the track in `getClips` order.
    pub clips: Vec<Clip>,
    /// The transport's loop in samples, when it loops.
    pub engine_loop: Option<(i64, i64)>,
}

impl Context {
    /// `value` is `{trackId, snapshot:{state, sampleRate, view:{tempos, signatures},
    /// tracks:[{clips}]}, events:{clipId:[{tick, words}]}}`.
    pub fn read(value: &Value) -> Result<Self, String> {
        let track_id = value["trackId"]
            .as_str()
            .ok_or("stepSequencer: no track")?
            .to_owned();
        let snapshot = &value["snapshot"];
        let view = projection::project(snapshot);
        let state = &snapshot["state"];
        let sample_rate = projection::number(&snapshot["sampleRate"], 48000.0).max(1.0);
        // Without master tempo points UAPMD plays a clip's ticks at the clip's own tempo;
        // with them, at the master tempo map (one tick resolution per timeline beat).
        let tempo_map = !projection::array(&snapshot["view"]["tempos"]).is_empty();
        let timeline_tempo = projection::number(&state["tempo"], 120.0).max(1.0);
        let signatures: Vec<_> = view
            .signatures
            .iter()
            .map(|s| seq::Signature {
                start: s.start,
                numerator: s.numerator,
                denominator: s.denominator,
            })
            .collect();
        let mut clips = Vec::new();
        let listed = snapshot["tracks"][0]["clips"].as_array();
        for clip in listed.into_iter().flatten() {
            if clip["clipType"] != "midi" {
                continue;
            }
            let Some(id) = clip["clipId"].as_str() else {
                continue;
            };
            let number = |key| projection::number(&clip[key], 0.0);
            let resolution = projection::number(&clip["tickResolution"], 480.0);
            let ticks_per_beat = if tempo_map {
                resolution
            } else {
                resolution * projection::number(&clip["tempo"], timeline_tempo) / timeline_tempo
            };
            let position = number("positionSamples");
            let start = view.beat((position - number("sourceOffsetSamples")) / sample_rate);
            let end = view.beat((position + number("durationSamples")) / sample_rate);
            let end_tick = ((end - start) * ticks_per_beat + 1e-6).floor().max(0.0) as u64;
            let grid = seq::Grid::new(
                &signatures,
                seq::Clip {
                    start,
                    ticks_per_beat,
                    end: end_tick,
                },
            );
            clips.push(Clip {
                id: id.to_owned(),
                grid,
                events: events(&value["events"][id]),
            });
        }
        let engine_loop = (state["loopEnabled"] == true).then(|| {
            (
                projection::number(&state["loopStartSamples"], 0.0) as i64,
                projection::number(&state["loopEndSamples"], 0.0) as i64,
            )
        });
        Ok(Self {
            track_id,
            view,
            sample_rate,
            clips,
            engine_loop,
        })
    }

    /// The first clip holding all of measure `number`, and the measure in its ticks.
    pub fn target(&self, number: u32) -> Result<(&Clip, seq::Measure), String> {
        let mut error = seq::Error::OutsideClip { measure: number };
        for clip in &self.clips {
            match clip.grid.measure(number) {
                Ok(measure) => return Ok((clip, measure)),
                Err(e) => error = e,
            }
        }
        Err(error.to_string())
    }

    /// The transport sample at the timeline `beat`.
    pub fn samples(&self, beat: f64) -> i64 {
        (self.view.seconds(beat) * self.sample_rate).round() as i64
    }
}

fn events(value: &Value) -> Vec<seq::Event> {
    projection::array(value)
        .iter()
        .filter_map(|event| {
            Some(seq::Event {
                tick: event["tick"].as_f64().filter(|t| *t >= 0.0)? as u64,
                words: projection::array(&event["words"])
                    .iter()
                    .map(|w| w.as_f64().unwrap_or(0.0) as u32)
                    .collect(),
            })
        })
        .collect()
}
