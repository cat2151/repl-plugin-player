//! A timeline snapshot split by cost: the light part is read on every periodic read, the
//! heavy part (the tempo map and each MIDI clip's events and MIDI) only for the clips whose
//! content changed, and is shared by every snapshot read until then.
use crate::projection::{self, View};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

#[derive(Clone)]
pub struct Snapshot {
    /// `src/timeline-read.js`'s result, without `view` and the clips' `midi`.
    pub light: Value,
    pub heavy: Arc<Heavy>,
}

pub struct Heavy {
    /// Differs between every two `Heavy` values made in this process.
    pub generation: u64,
    /// `TimelineView::tempoMap` (`uapmd-host/timeline_view.hpp`): `{tempos, signatures}`.
    pub tempo_map: Value,
    /// Each MIDI clip's heavy part by clip id.
    pub clips: HashMap<String, Arc<ClipData>>,
}

pub struct ClipData {
    /// The clip's events in `TimelineView::read`: `[{sample, words}]`; null when it has none.
    pub events: Value,
    /// The clip's entry in `src/timeline-midi.js`'s result.
    pub midi: Value,
}

impl Heavy {
    pub fn new(tempo_map: Value, clips: HashMap<String, Arc<ClipData>>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            tempo_map,
            clips,
        }
    }

    /// The heavy part read as `view` (`TimelineView::read`) and `midi`
    /// (`src/timeline-midi.js`), for the clips either names.
    pub fn read(view: Value, midi: Map<String, Value>) -> Self {
        Self::new(Value::Null, HashMap::new()).replaced(view, midi, &[], |_| true)
    }

    /// This heavy part with the clips `read` names (`view` and `midi`, read as for
    /// [`Self::read`]) read again: each of `ids` is dropped first, so a clip in `ids` that
    /// `read` lacks is gone. Only the clips `keep` accepts are kept.
    pub fn replaced(
        &self,
        mut view: Value,
        midi: Map<String, Value>,
        ids: &[String],
        keep: impl Fn(&str) -> bool,
    ) -> Self {
        let mut clips = self.clips.clone();
        for id in ids {
            clips.remove(id);
        }
        let mut events: HashMap<String, Value> = HashMap::new();
        for track in view["tracks"].as_array_mut().into_iter().flatten() {
            for clip in track["clips"].as_array_mut().into_iter().flatten() {
                if let Some(id) = id_text(&clip["clipId"]) {
                    events.insert(id, clip["events"].take());
                }
            }
        }
        let mut midi: HashMap<String, Value> = midi.into_iter().collect();
        let read: HashSet<String> = events.keys().chain(midi.keys()).cloned().collect();
        for id in read {
            let events = events.remove(&id).unwrap_or(Value::Null);
            let midi = midi.remove(&id).unwrap_or(Value::Null);
            clips.insert(id, Arc::new(ClipData { events, midi }));
        }
        clips.retain(|id, _| keep(id));
        let tempo_map = json!({"tempos": view["tempos"].take(),
            "signatures": view["signatures"].take()});
        Self::new(tempo_map, clips)
    }
}

impl Default for Heavy {
    fn default() -> Self {
        Self::new(Value::Null, HashMap::new())
    }
}

impl Snapshot {
    fn clip(&self, clip: &Value) -> Option<&ClipData> {
        clip_id(clip).and_then(|id| self.heavy.clips.get(&id).map(|clip| &**clip))
    }

    /// The MIDI of `clip`, one of the light part's clips; null for other clips.
    pub fn midi(&self, clip: &Value) -> &Value {
        self.clip(clip).map_or(&Value::Null, |clip| &clip.midi)
    }

    /// The `view` events of `clip`, one of the light part's clips; null for other clips.
    pub fn events(&self, clip: &Value) -> &Value {
        self.clip(clip).map_or(&Value::Null, |clip| &clip.events)
    }

    /// The snapshot as one value: `view` (as `TimelineView::read` gives it) beside the light
    /// part and `midi` on every clip.
    pub fn to_value(&self) -> Value {
        let mut value = self.light.clone();
        let midi: Vec<Value> = clips(&self.light)
            .map(|clip| self.midi(clip).clone())
            .collect();
        for (clip, midi) in clips_mut(&mut value).zip(midi) {
            clip["midi"] = midi;
        }
        let tracks: Vec<Value> = (self.light["tracks"].as_array().into_iter().flatten())
            .map(|track| {
                let clips: Vec<Value> = (track["clips"].as_array().into_iter().flatten())
                    .filter(|clip| !self.events(clip).is_null())
                    .map(|clip| json!({"clipId": clip["clipId"], "events": self.events(clip)}))
                    .collect();
                json!({"trackId": track["trackId"], "clips": clips})
            })
            .collect();
        if let Some(object) = value.as_object_mut() {
            let map = &self.heavy.tempo_map;
            object.insert(
                "view".into(),
                json!({"tempos": map["tempos"], "signatures": map["signatures"],
                    "tracks": tracks}),
            );
        }
        value
    }

    pub fn project(&self) -> View {
        self.project_with_recording(&self.light["recordingProgress"])
    }

    pub fn project_with_recording(&self, progress: &Value) -> View {
        projection::build(
            &self.light,
            &self.heavy.tempo_map,
            &|_, clip| self.events(clip),
            &|clip| self.midi(clip),
            progress,
        )
    }
}

/// Splits a snapshot written as one value, as [`Snapshot::to_value`] gives it.
impl From<Value> for Snapshot {
    fn from(mut value: Value) -> Self {
        let mut midi = Map::new();
        for clip in clips_mut(&mut value) {
            let taken = clip.as_object_mut().and_then(|clip| clip.remove("midi"));
            if let Some((id, taken)) = clip_id(clip).zip(taken) {
                midi.insert(id, taken);
            }
        }
        let view = (value.as_object_mut())
            .and_then(|value| value.remove("view"))
            .unwrap_or(Value::Null);
        Self {
            light: value,
            heavy: Arc::new(Heavy::read(view, midi)),
        }
    }
}

/// The projection of the last snapshot. It is built again only when what it is built from
/// changes; the transport and the evolve gains, which change while playing, are set again
/// on every call.
#[derive(Default)]
pub struct Projected {
    key: Value,
    view: Option<View>,
}

impl Projected {
    /// The view of `snapshot` with `progress` (`recording::preview`); give it back with
    /// [`Self::put`] to keep it for the next call.
    pub fn take(&mut self, snapshot: &Snapshot, progress: Option<&Value>) -> View {
        let progress = progress.unwrap_or(&snapshot.light["recordingProgress"]);
        let key = key(snapshot, progress);
        match self.view.take() {
            Some(mut view) if key == self.key => {
                projection::refresh(&mut view, &snapshot.light);
                view
            }
            _ => {
                self.key = key;
                snapshot.project_with_recording(progress)
            }
        }
    }

    pub fn put(&mut self, view: View) {
        self.view = Some(view);
    }
}

/// What a projection is built from, without what [`projection::refresh`] sets.
fn key(snapshot: &Snapshot, progress: &Value) -> Value {
    let mut light = snapshot.light.clone();
    let state = light["state"].take();
    if let Some(light) = light.as_object_mut() {
        light.remove("evolve");
    }
    // Where the arpeggio is moves while it plays; only whether it is known changes the clips.
    if let Some(arpeggio) = light["arpeggio"].as_object_mut() {
        let known = arpeggio.get("place").is_some_and(|place| !place.is_null());
        arpeggio.insert("place".into(), known.into());
    }
    if let Some(tracks) = light["tracks"].as_array_mut() {
        for track in tracks.iter_mut().filter_map(Value::as_object_mut) {
            track.remove("mix");
        }
    }
    let transport = ["tempo", "loopEnabled", "loopStartSamples", "loopEndSamples"]
        .map(|key| state[key].clone());
    json!({"generation": snapshot.heavy.generation, "light": light,
        "transport": transport, "progress": progress})
}

fn clips(snapshot: &Value) -> impl Iterator<Item = &Value> {
    snapshot["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|track| track["clips"].as_array())
        .flatten()
}

fn clips_mut(snapshot: &mut Value) -> impl Iterator<Item = &mut Value> {
    snapshot["tracks"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|track| track["clips"].as_array_mut())
        .flatten()
}

/// A MIDI clip's id as `timeline-midi.js` keys it.
pub fn clip_id(clip: &Value) -> Option<String> {
    (clip["clipType"] == "midi")
        .then(|| id_text(&clip["clipId"]))
        .flatten()
}

fn id_text(id: &Value) -> Option<String> {
    (id.as_str().map(String::from)).or_else(|| id.as_i64().map(|id| id.to_string()))
}

/// The ids of the light part's MIDI clips.
pub fn midi_clip_ids(light: &Value) -> impl Iterator<Item = String> + '_ {
    clips(light).filter_map(clip_id)
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;
