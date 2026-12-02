//! The timeline snapshot the panes draw, read on the UI/control thread every 100 ms.
//!
//! The MIDI of the clips is most of the snapshot, so it is read by a second script only
//! when the project document revision or the load count moves, or a MIDI clip appears
//! that the kept MIDI lacks; every other read reuses the kept MIDI. Tracks, nodes and
//! graphs are not kept by revision: UAPMD can suppress the graph-changed event.
use super::Control;
use crate::resources::Source;
use serde_json::{json, Map, Value};

#[path = "signal_graph.rs"]
mod signal_graph;

pub static TIMELINE_READ: Source =
    Source::new("src/timeline-read.js", include_str!("../timeline-read.js"));
pub static TIMELINE_MIDI: Source =
    Source::new("src/timeline-midi.js", include_str!("../timeline-midi.js"));

/// The MIDI of every MIDI clip by clip id, as of `key` (revision, project loads).
#[derive(Default)]
pub(super) struct KeptMidi {
    key: Option<(Value, Value)>,
    clips: Map<String, Value>,
}

impl Control {
    pub fn read_timeline(&self) -> Result<Value, String> {
        self.read_timeline_with_signal_graph(false)
    }

    pub fn read_timeline_with_signal_graph(&self, signal_graph: bool) -> Result<Value, String> {
        // Public clip data plus private, read-only playback/display metadata.
        let reply = self
            .host
            .call(json!({"command":"timeline-view", "code":TIMELINE_READ.text()?, "signalGraph":signal_graph}))?;
        let mut snapshot = parse_result(&reply)?;
        snapshot["view"] = reply["view"].clone();
        if signal_graph {
            let mut graph = reply["signalGraph"].clone();
            signal_graph::describe(&mut graph, &snapshot);
            snapshot["signalGraph"] = graph;
        }
        if let Some(snapshot) = snapshot.as_object_mut() {
            snapshot.remove("signalPatches");
        }
        let revision = self.host.call(json!({"command":"project-revision"}))?["revision"].clone();
        let key = (revision, snapshot["projectLoads"].clone());
        let mut kept = self.kept_midi.borrow_mut();
        if kept.key.as_ref() != Some(&key)
            || midi_clip_ids(&snapshot).any(|id| !kept.clips.contains_key(&id))
        {
            let reply = self
                .host
                .call(json!({"command":"eval", "code":TIMELINE_MIDI.text()?}))?;
            let Value::Object(clips) = parse_result(&reply)? else {
                return Err(crate::i18n::t("m050").into());
            };
            *kept = KeptMidi {
                key: Some(key),
                clips,
            };
        }
        for clip in clips_mut(&mut snapshot) {
            clip["midi"] = clip_id(clip)
                .and_then(|id| kept.clips.get(&id))
                .cloned()
                .unwrap_or(Value::Null);
        }
        if let Some(progress) = crate::recording::preview(&snapshot) {
            snapshot["recordingProgress"] = progress;
        }
        Ok(snapshot)
    }
}

fn parse_result(reply: &Value) -> Result<Value, String> {
    serde_json::from_str(reply["result"].as_str().ok_or(crate::i18n::t("m050"))?)
        .map_err(|error| error.to_string())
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
fn clip_id(clip: &Value) -> Option<String> {
    (clip["clipType"] == "midi")
        .then(|| clip["clipId"].as_i64())
        .flatten()
        .map(|id| id.to_string())
}

fn midi_clip_ids(snapshot: &Value) -> impl Iterator<Item = String> + '_ {
    snapshot["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|track| track["clips"].as_array())
        .flatten()
        .filter_map(clip_id)
}
