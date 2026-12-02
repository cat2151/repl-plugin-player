use super::{Editor, Layout, PaneKey, PreviewInput};
use crate::graph_scopes::Pair;
use repl_extension_api::signal_graph::PreviewTarget;
use std::collections::HashSet;

impl Editor {
    pub(in crate::gui) fn sync_scope_panes(&mut self, layout: &Layout) {
        let panes = &mut self.scope_panes;
        let instances = layout.extension_instances();
        if !panes.selections.is_empty() || !panes.saved.is_empty() {
            let shown = |(name, id): &PaneKey| instances.contains(&(name.as_str(), id.as_deref()));
            panes.selections.retain(|key, _| shown(key));
            panes.saved.retain(|key, _| shown(key));
        }
        let mut targets: HashSet<_> = panes
            .selections
            .values()
            .filter(|input| {
                panes
                    .sources
                    .iter()
                    .any(|source| source.endpoint == input.endpoint)
            })
            .collect();
        let graph = self.signal_graph.as_ref();
        let request = graph.and_then(|graph| graph.preview_request.take());
        let graph = graph.filter(|_| panes.signal_graph_visible);
        let preview = match graph.zip(request) {
            Some((_, PreviewTarget::Audio(endpoint))) => {
                let midi_node_id = panes.midi_nodes.get(&endpoint.track_id);
                Some(PreviewInput::Audio(PreviewInput::capture(
                    endpoint,
                    midi_node_id,
                    &targets,
                )))
            }
            Some((_, PreviewTarget::Notes(track))) => Some(PreviewInput::Notes(track)),
            Some((graph, PreviewTarget::EffectComparison(instance))) => {
                match super::comparisons::effect_endpoints(graph, instance) {
                    Some([Some(input), Some(output)]) => Some(PreviewInput::EffectComparison(
                        instance,
                        Pair([input, output]),
                    )),
                    _ => None,
                }
            }
            None => None,
        };
        if let Some(PreviewInput::Audio(input)) = &preview {
            targets.insert(input);
        }
        let mut pairs = panes.comparisons.sync(&instances);
        if let Some(PreviewInput::EffectComparison(_, pair)) = &preview {
            pairs.insert(pair.clone());
        }
        let result = self
            .control
            .as_mut()
            .and_then(crate::control::Control::graph_scopes)
            .map(|scopes| scopes.sync(targets, pairs, graph));
        match result {
            Some(Ok(())) => panes.error = None,
            Some(Err(error)) if panes.error.as_ref() != Some(&error) => {
                panes.error = Some(error.clone());
                self.error(crate::i18n::t("pane_scope"), error);
            }
            _ => {}
        }
        self.scope_panes.signal_graph_preview = preview;
    }
}
