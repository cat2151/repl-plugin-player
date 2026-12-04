//! The timeline snapshot the panes draw, read on the UI/control thread every 100 ms.
//!
//! The heavy part (the tempo map and each MIDI clip's events and MIDI) is read again only
//! when the project document revision, the load count or the sample rate moves, and then
//! only for the clips `uapmd_host.dll` was told changed (`timeline-changes`); every read
//! between shares the kept one (ADR 0056, 0057). Tracks, nodes and graphs are read every
//! time: UAPMD can suppress the graph-changed event.
use super::Control;
use crate::resources::Source;
use crate::timeline::snapshot::{midi_clip_ids, Heavy, Snapshot};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::Arc;

#[path = "signal_graph.rs"]
mod signal_graph;

pub static TIMELINE_READ: Source =
    Source::new("src/timeline-read.js", include_str!("../timeline-read.js"));
pub static TIMELINE_MIDI: Source =
    Source::new("src/timeline-midi.js", include_str!("../timeline-midi.js"));

/// The heavy part as of `key` (revision, project loads, sample rate).
#[derive(Default)]
pub(super) struct Kept {
    key: Option<[Value; 3]>,
    heavy: Arc<Heavy>,
}

impl Control {
    /// The snapshot as one value, as [`Snapshot::to_value`] gives it.
    pub fn read_timeline(&self) -> Result<Value, String> {
        self.read_timeline_with_signal_graph(false)
    }

    pub fn read_timeline_with_signal_graph(&self, signal_graph: bool) -> Result<Value, String> {
        Ok(self.read_snapshot(signal_graph)?.to_value())
    }

    pub fn read_snapshot(&self, signal_graph: bool) -> Result<Snapshot, String> {
        let revision = self.host.call(json!({"command":"project-revision"}))?["revision"].clone();
        // Public clip data plus private, read-only playback/display metadata.
        let reply = self.host.call(
            json!({"command":"timeline-view", "code":TIMELINE_READ.text()?,
            "signalGraph":signal_graph, "view":false}),
        )?;
        let mut light = parse_result(&reply)?;
        if signal_graph {
            let mut graph = reply["signalGraph"].clone();
            signal_graph::describe(&mut graph, &light);
            light["signalGraph"] = graph;
        }
        if let Some(light) = light.as_object_mut() {
            light.remove("signalPatches");
        }
        let key = [
            revision,
            light["projectLoads"].clone(),
            light["sampleRate"].clone(),
        ];
        let mut kept = self.kept_timeline.borrow_mut();
        let shown: HashSet<String> = midi_clip_ids(&light).collect();
        let unread = |kept: &Kept, changed: &[String]| {
            (shown.iter()).any(|id| !kept.heavy.clips.contains_key(id) && !changed.contains(id))
        };
        if kept.key.as_ref() != Some(&key) || unread(&kept, &[]) {
            // Taken before the heavy part is read, so a change made after the take is
            // still kept for the next read, which the revision it moved starts. The key is
            // cleared until the read succeeds, so a failed read is followed by a full one
            // instead of losing the taken changes.
            let previous = kept.key.take();
            let changes = self.host.call(json!({"command":"timeline-changes"}))?["changes"].take();
            let changed: Vec<String> = (changes["clips"].as_array().into_iter().flatten())
                .filter_map(|id| id.as_str().map(String::from))
                .collect();
            let same_project = previous.is_some_and(|kept| kept[1..] == key[1..]);
            let full = !same_project || changes["full"] == true || unread(&kept, &changed);
            let dropped = kept.heavy.clips.keys().any(|id| !shown.contains(id));
            let keep = |id: &str| shown.contains(id);
            let heavy = if full {
                let (view, midi) = self.read_heavy(None)?;
                Some(Heavy::read(view, midi))
            } else if !changed.is_empty() || dropped {
                // Only the light part's MIDI clips: a changed id can also be a removed clip
                // or the master track's clip, which `getClipUmpEvents` rejects.
                let shown: Vec<String> = (changed.iter())
                    .filter(|id| shown.contains(*id))
                    .cloned()
                    .collect();
                let (view, midi) = match shown.is_empty() {
                    true => (kept.heavy.tempo_map.clone(), Map::new()),
                    false => self.read_heavy(Some(&shown))?,
                };
                Some(kept.heavy.replaced(view, midi, &changed, keep))
            } else {
                None
            };
            kept.key = Some(key);
            if let Some(heavy) = heavy {
                kept.heavy = Arc::new(heavy);
            }
        }
        if let Some(progress) = crate::recording::preview(&light) {
            light["recordingProgress"] = progress;
        }
        Ok(Snapshot {
            light,
            heavy: kept.heavy.clone(),
        })
    }

    /// `TimelineView::read`'s `view` and `src/timeline-midi.js`'s result for the clips
    /// `ids`, or for every MIDI clip.
    fn read_heavy(&self, ids: Option<&[String]>) -> Result<(Value, Map<String, Value>), String> {
        let code = format!("{}({})", TIMELINE_MIDI.text()?.trim_end(), json!(ids));
        let mut request =
            json!({"command":"timeline-view", "code":code, "signalGraph":false, "view":true});
        if let Some(ids) = ids {
            request["clips"] = json!(ids);
        }
        let mut reply = self.host.call(request)?;
        let Value::Object(midi) = parse_result(&reply)? else {
            return Err(crate::i18n::t("m050").into());
        };
        Ok((reply["view"].take(), midi))
    }
}

fn parse_result(reply: &Value) -> Result<Value, String> {
    serde_json::from_str(reply["result"].as_str().ok_or(crate::i18n::t("m050"))?)
        .map_err(|error| error.to_string())
}
