//! The Signal Graph pane: the project's tracks and nodes drawn by `builtin.dll`, and the
//! clicks on them carried to the engine.
//! The rest of the app calls in only through thin entries (ADR 0067).
use super::Editor;
use crate::{
    control::Control,
    host::PluginKey,
    patch_browse,
    patch_browser::Event,
    patch_reference::Source as PatchSource,
    resident_ipc::{NodeBrowser, NodePreset, Selected},
    resources::Source,
};
use eframe::egui;
use repl_extension_api::{
    Frame,
    signal_graph::{Graph, Node, Track},
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use timeline_view::{Snapshot, projection::View};

#[cfg(test)]
mod draw_tests;
pub(super) mod observations;

static APPLY: Source = Source::new(
    "src/signal-graph-preset.js",
    include_str!("../signal-graph-preset.js"),
);

impl Editor {
    pub(super) fn signal_graph_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame<'_>,
        view: Option<&View>,
    ) {
        // A shorter-lived frame, so it can borrow the graph.
        let mut frame = frame;
        if !self.scope_panes.signal_graph_visible && ui.is_visible() {
            self.read_signal_graph_observations(view);
            self.scope_panes.signal_graph_visible = true;
        }
        frame.signal_graph = self.signal_graph.as_ref();
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
    }

    pub(super) fn update_signal_graph(&mut self) {
        let result = (|| {
            if let Some(graph) = &self.signal_graph {
                if let Some(instance) = graph.clicked_plugin.take()
                    && let Some(request) = node_request(graph, instance, self.timeline.as_ref())
                {
                    patch_browse::open_node(instance, graph.project_loads, request)?;
                }
                if let Some(instance) = graph.clicked_plugin_ui.take() {
                    let control = self
                        .control
                        .as_mut()
                        .ok_or_else(|| crate::i18n::t("m061"))?;
                    control.show_signal_graph_plugin_ui(instance, graph.project_loads)?;
                }
                let mut changed = false;
                for (clicked, field) in [
                    (&graph.clicked_track_volume, "muted"),
                    (&graph.clicked_track_input, "solo"),
                ] {
                    let Some(track) = clicked
                        .take()
                        .and_then(|index| graph.tracks.iter().find(|track| track.index == index))
                    else {
                        continue;
                    };
                    let control = self
                        .control
                        .as_mut()
                        .ok_or_else(|| crate::i18n::t("m061"))?;
                    control.toggle_signal_graph_mix(&track.id, graph.project_loads, field)?;
                    changed = true;
                }
                if let Some(instance) = graph.clicked_effect_bypass.take() {
                    let control = self
                        .control
                        .as_mut()
                        .ok_or_else(|| crate::i18n::t("m061"))?;
                    control.toggle_signal_graph_bypass(instance, graph.project_loads)?;
                    changed = true;
                }
                if changed {
                    self.refresh_timeline();
                }
            }
            if let Some(((instance, project_loads), request, events)) = patch_browse::poll_node() {
                for event in events {
                    match event {
                        Event::Selected(selected) => {
                            let result = self.apply_node_preset(
                                instance,
                                project_loads,
                                &request,
                                &selected,
                            );
                            if let Ok(next) = result.as_ref() {
                                patch_browse::move_node(request.request, *next, &selected.plugin);
                            }
                            patch_browse::answer_node(result.map(|_| ()))?;
                        }
                        Event::Closed(Some(error)) => return Err(error),
                        _ => {}
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.error(crate::i18n::t("pane_signal_graph"), error);
        }
    }

    fn apply_node_preset(
        &mut self,
        instance: i32,
        project_loads: u64,
        request: &NodeBrowser,
        selected: &Selected,
    ) -> Result<i32, String> {
        if !request.matches_target(selected.target) {
            return Err(crate::i18n::t("patch_browse_01").into());
        }
        let control = self
            .control
            .as_mut()
            .ok_or_else(|| crate::i18n::t("m061"))?;
        let instance = apply(control, instance, project_loads, request, selected)?;
        self.refresh_timeline();
        Ok(instance)
    }
}

fn node_request(graph: &Graph, instance: i32, snapshot: Option<&Snapshot>) -> Option<NodeBrowser> {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let (master, track, node) = find_node(graph, instance)?;
    let drum_track = (!master
        && !track.id.is_empty()
        && snapshot.is_some_and(|snapshot| {
            super::clip_panes::is_drum_track(&snapshot.project(), &track.id)
        }))
    .then_some(track.index);
    Some(NodeBrowser {
        request: NEXT.fetch_add(1, Ordering::Relaxed),
        master,
        plugin: PluginKey {
            format: node.plugin_format.clone()?,
            id: node.plugin_id.clone()?,
            name: node.name.clone(),
            vendor: String::new(),
            bundle_path: String::new(),
        },
        event_input: node.event_input,
        drum_track,
        preset: node.patch_name.as_ref().map(|label| NodePreset {
            label: label.clone(),
            path: node.patch_path.clone(),
            value: node.patch_value.clone(),
        }),
    })
}

pub(super) fn find_node(graph: &Graph, instance: i32) -> Option<(bool, &Track, &Node)> {
    graph
        .tracks
        .iter()
        .map(|track| (false, track))
        .chain(graph.master.iter().map(|track| (true, track)))
        .find_map(|(master, track)| {
            let node = track
                .nodes
                .iter()
                .find(|node| node.instance_id == Some(instance))?;
            Some((master, track, node))
        })
}

fn apply(
    control: &mut Control,
    instance: i32,
    project_loads: u64,
    request: &NodeBrowser,
    selected: &Selected,
) -> Result<i32, String> {
    let mut snapshot = control.read_timeline_with_signal_graph(true)?;
    let graph: Graph = serde_json::from_value(snapshot["signalGraph"].take())
        .map_err(|error| error.to_string())?;
    let track = find_node(&graph, instance)
        .filter(|(master, _, node)| {
            graph.project_loads == project_loads
                && *master == request.master
                && node.plugin_format.as_deref() == Some(request.plugin.format.as_str())
                && node.plugin_id.as_deref() == Some(request.plugin.id.as_str())
        })
        .map(|(_, track, _)| track)
        .ok_or_else(|| crate::i18n::t("signal_graph_preset_node_missing"))?;
    let arguments = json!({
        "instance": instance,
        "plugin": selected.plugin.id,
        "file": patch_browse::state_file(selected)?,
        "patch": preset_selection(selected),
        "trackId": track.id,
        "master": request.master,
        "replacement": (selected.plugin.format != request.plugin.format || selected.plugin.id != request.plugin.id)
            .then_some(&selected.plugin),
    });
    eval_preset(control, &arguments)
}

fn preset_selection(selected: &Selected) -> Option<Value> {
    let source = selected
        .reference
        .as_deref()
        .map(|reference| &reference.source);
    selected.preset_name.as_ref().map(|label| match source {
        Some(PatchSource::Effect { path, value }) => {
            json!({"label":label,"path":path,"value":value})
        }
        Some(PatchSource::Catalog { path, .. })
            if matches!(selected.target, crate::resident_ipc::Open::Kit { .. }) =>
        {
            json!({"label":label,"path":path})
        }
        _ => json!({"label":label,"path":label}),
    })
}

pub(crate) fn eval_preset(control: &mut Control, arguments: &Value) -> Result<i32, String> {
    let result = control.eval(
        &format!(
            "__replPatchSelect('node', {{plugin:{}, patch:{}}}, () => ({})({arguments}))",
            arguments["plugin"],
            arguments["patch"]["label"],
            APPLY.text()?.trim_end().trim_end_matches(';')
        ),
        "Signal Flow preset",
    )?;
    // The script engine writes the id 0 as `0.0`.
    let instance: f64 = serde_json::from_str(&result).map_err(|error| error.to_string())?;
    Ok(instance as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_flow_remembers_the_catalog_path_of_the_selected_drum_kit() {
        let mut selected = crate::patch_browser::tests::selected("Same kit");
        selected.target = crate::resident_ipc::Open::Kit {
            track: 3,
            layer: None,
            song: 0,
            request: 1,
        };
        selected.reference = Some(Box::new(crate::patch_reference::PatchReference {
            plugin: selected.plugin.clone(),
            source: PatchSource::Catalog {
                path: "X:/kits/current.sfz".into(),
                file: "X:/kits/current.sfz".into(),
            },
            display: "Same kit".into(),
        }));
        assert_eq!(
            preset_selection(&selected),
            Some(json!({"label":"Same kit","path":"X:/kits/current.sfz"}))
        );
    }

    #[test]
    fn signal_flow_uses_drum_kit_only_for_channel_ten_tracks() {
        let lane = json!({
            "id": "track-id", "index": 3, "inputs": 1, "outputs": 1,
            "muted": false, "solo": false,
            "nodes": [{"id":"synth", "name":"Synth", "instance_id":42,
                       "plugin_format":"CLAP", "plugin_id":"test.synth", "bypassed":false}]
        });
        let graph: Graph = serde_json::from_value(json!({
            "tracks":[lane], "routes":[]
        }))
        .unwrap();
        let mut snapshot = json!({
            "tracks":[{"trackIndex":3, "trackId":"track-id", "clips":[
                {"clipId":1, "clipType":"midi", "durationSamples":24000},
                {"clipId":2, "clipType":"midi", "durationSamples":24000, "muted":true}
            ]}],
            "view":{"tracks":[{"trackId":"track-id", "clips":[
                {"clipId":1, "events":[{"sample":0, "words":[0x20992464u32]}]},
                {"clipId":2, "events":[{"sample":0, "words":[0x20903c64u32]}]}
            ]}]}
        });
        let node = node_request(&graph, 42, Some(&snapshot.clone().into())).unwrap();
        assert!(matches!(
            node.kit_target(),
            Some(crate::resident_ipc::Open::Kit { track: 3, .. })
        ));

        snapshot["tracks"][0]["clips"][1]["muted"] = json!(false);
        assert!(
            node_request(&graph, 42, Some(&snapshot.clone().into()))
                .unwrap()
                .kit_target()
                .is_none()
        );
        snapshot["tracks"][0]["clips"] = json!([]);
        assert!(
            node_request(&graph, 42, Some(&snapshot.clone().into()))
                .unwrap()
                .kit_target()
                .is_none()
        );
    }
}
