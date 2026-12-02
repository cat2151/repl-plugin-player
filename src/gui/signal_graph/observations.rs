use super::super::{clip_panes, Editor};
use crate::{
    control::Control,
    graph_scopes::{Input, Pair},
    timeline::projection::View,
};
use repl_extension_api::{audio::Endpoint, clips::NoteFlow, signal_graph::AudioObservation};
use std::collections::HashSet;

pub(in crate::gui) enum PreviewInput {
    Audio(Input),
    Notes(String),
    EffectComparison(i32, Pair),
}

impl PreviewInput {
    pub(in crate::gui) fn capture(
        endpoint: Endpoint,
        midi_node_id: Option<&String>,
        registered: &HashSet<&Input>,
    ) -> Input {
        registered
            .iter()
            .copied()
            .filter(|input| input.endpoint == endpoint)
            .min_by_key(|&input| {
                (
                    input.midi_node_id.as_ref() != midi_node_id,
                    &input.midi_node_id,
                )
            })
            .cloned()
            .unwrap_or_else(|| Input {
                endpoint,
                midi_node_id: midi_node_id.cloned(),
            })
    }
}

impl Editor {
    pub(in crate::gui) fn read_signal_graph_observations(&mut self, view: Option<&View>) {
        let Some(graph) = self.signal_graph.as_mut() else {
            return;
        };
        graph.audio_observations.clear();
        graph.audio_preview = None;
        graph.note_preview = None;
        graph.effect_preview = None;
        graph.note_tracks.clear();
        let panes = &self.scope_panes;
        if let Some(scopes) = self.control.as_mut().and_then(Control::graph_scopes) {
            scopes.read_activity(graph);
            for name in [
                crate::extension::SPECTRUM,
                "builtin/spectrogram",
                "builtin/scope",
                "builtin/lissajous",
            ] {
                let mut seen = HashSet::new();
                for (key, input) in &panes.selections {
                    if key.0 != name
                        || panes.selected_index(key).is_none()
                        || !scopes.has_subscription(input)
                        || !seen.insert(&input.endpoint)
                    {
                        continue;
                    }
                    let observation = match name {
                        crate::extension::SPECTRUM => {
                            let Some(feed) = scopes.spectrum_feed(input) else {
                                continue;
                            };
                            AudioObservation::Spectrum(feed)
                        }
                        "builtin/spectrogram" => {
                            AudioObservation::Spectrogram(scopes.spectrogram(input))
                        }
                        "builtin/scope" => {
                            let display = panes
                                .paired
                                .get(input)
                                .cloned()
                                .unwrap_or_else(|| scopes.display(input));
                            AudioObservation::Oscilloscope(display)
                        }
                        _ => AudioObservation::Lissajous(scopes.lissajous(input)),
                    };
                    graph
                        .audio_observations
                        .entry(input.endpoint.clone())
                        .or_default()
                        .push(observation);
                }
            }
            if let Some(PreviewInput::Audio(input)) = &panes.signal_graph_preview {
                if let Some(feed) = scopes.spectrum_feed(input) {
                    graph.audio_preview = Some((
                        input.endpoint.clone(),
                        [
                            AudioObservation::Spectrum(feed),
                            AudioObservation::Spectrogram(scopes.spectrogram(input)),
                            AudioObservation::Oscilloscope(scopes.display(input)),
                            AudioObservation::Lissajous(scopes.lissajous(input)),
                        ],
                    ));
                }
            }
            if let Some(PreviewInput::EffectComparison(instance, pair)) =
                &panes.signal_graph_preview
            {
                graph.effect_preview = scopes.comparison(pair).map(|frame| (*instance, frame));
            }
        }
        if let Some(view) = view {
            graph.note_tracks.extend(
                view.tracks
                    .iter()
                    .filter(|track| !track.audio_only())
                    .map(|track| track.id.clone()),
            );
            if let Some(PreviewInput::Notes(id)) = &panes.signal_graph_preview {
                if graph.note_tracks.contains(id) {
                    graph.note_preview = Some((
                        id.clone(),
                        NoteFlow {
                            notes: clip_panes::notes(view, id),
                            playhead: view.playhead_after(self.timeline_at.elapsed().as_secs_f64()),
                            playing: view.playing,
                            repeat: view.loop_start.zip(view.loop_end),
                        },
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use repl_extension_api::audio::Direction;

    #[test]
    fn preview_reuses_a_capture_even_with_a_different_midi_source() {
        let endpoint = Endpoint {
            track_id: "keys".into(),
            node_id: Some("delay".into()),
            direction: Direction::Input,
            bus: 1,
        };
        let registered = Input {
            endpoint: endpoint.clone(),
            midi_node_id: None,
        };
        let preferred = "synth".to_owned();
        assert_eq!(
            PreviewInput::capture(
                endpoint.clone(),
                Some(&preferred),
                &HashSet::from([&registered])
            ),
            registered,
        );
        let output = Endpoint {
            direction: Direction::Output,
            ..endpoint
        };
        assert_eq!(
            PreviewInput::capture(
                output.clone(),
                Some(&preferred),
                &HashSet::from([&registered])
            ),
            Input {
                endpoint: output,
                midi_node_id: Some(preferred)
            },
        );
    }
}
