use super::{layout::Lane, topology};
use eframe::egui::{self, emath::TSTransform, vec2, Color32, Id, Pos2, Rect, Stroke, Ui};
use repl_extension_api::{
    audio::{self, Direction},
    signal_graph::{AudioObservation, Endpoint, Graph, PreviewTarget},
};
use std::mem::discriminant;

const PLOT_SIZE: egui::Vec2 = vec2(256.0, 144.0);

pub(super) fn add_preview_pins(lanes: &mut [Lane<'_>], graph: &Graph) {
    for (lane, track) in lanes.iter_mut().zip(&graph.tracks) {
        if !track.id.is_empty() {
            let output = lane.nodes.get_mut(&Endpoint::Output).unwrap();
            for bus in 0..track.outputs {
                output.pins.insert((true, false, bus));
            }
        }
        if graph.note_tracks.contains(lane.track_id) {
            lane.nodes
                .get_mut(&Endpoint::Input)
                .unwrap()
                .pins
                .insert((true, true, 0));
        }
    }
}

pub(super) fn markers(lanes: &[Lane<'_>], graph: &Graph, transform: TSTransform) -> Vec<Marker> {
    let mut markers = Vec::new();
    for (lane, track) in lanes.iter().zip(&graph.tracks) {
        if track.id.is_empty() {
            continue;
        }
        let mut add_audio = |node: &super::layout::Node, node_id: Option<&str>, output, bus| {
            let Some(pin) = node.pin(output, false, bus) else {
                return;
            };
            let endpoint = audio::Endpoint {
                track_id: track.id.clone(),
                node_id: node_id.map(str::to_owned),
                direction: if output {
                    Direction::Output
                } else {
                    Direction::Input
                },
                bus,
            };
            markers.push(Marker::new(
                node.id.with(("audio-observation", output, bus)),
                pin,
                output,
                transform,
                PortPreview::Audio(endpoint),
            ));
        };
        for info in track.nodes.iter().filter(|info| info.plugin_id.is_some()) {
            let node = &lane.nodes[&topology::node(&info.id)];
            for &(output, event, bus) in &node.pins {
                let enabled = if output { &info.outputs } else { &info.inputs };
                if !event && enabled.as_ref().is_none_or(|buses| buses.contains(&bus)) {
                    add_audio(node, Some(&info.id), output, bus);
                }
            }
        }
        for bus in 0..track.outputs {
            add_audio(&lane.nodes[&Endpoint::Output], None, true, bus);
        }
        let input = &lane.nodes[&Endpoint::Input];
        if let Some(pin) = input
            .pin(true, true, 0)
            .filter(|_| graph.note_tracks.contains(lane.track_id))
        {
            markers.push(Marker::new(
                input.id.with("note-observation"),
                pin,
                true,
                transform,
                PortPreview::Notes(track.id.clone()),
            ));
        }
    }
    markers
}

pub(super) struct Marker {
    id: Id,
    pin: Pos2,
    pub rect: Rect,
    target: PortPreview,
}

enum PortPreview {
    Audio(audio::Endpoint),
    Notes(String),
}

impl Marker {
    fn new(id: Id, pin: Pos2, output: bool, transform: TSTransform, target: PortPreview) -> Self {
        let side = if output { 1.0 } else { -1.0 };
        let center = pin + vec2(12.0 * side, -6.0);
        Self {
            id,
            pin: transform * pin,
            rect: transform * Rect::from_center_size(center, vec2(12.0, 10.0)),
            target,
        }
    }

    pub(super) fn show(self, ui: &Ui, graph: &Graph, audio: Color32, event: Color32, scale: f32) {
        if !ui.is_rect_visible(self.rect) {
            return;
        }
        let painter = ui.painter();
        let center = self.rect.center();
        let color = match &self.target {
            PortPreview::Audio(endpoint)
                if graph.audio_observations.contains_key(endpoint)
                    || graph
                        .audio_preview
                        .as_ref()
                        .is_some_and(|(port, _)| port == endpoint) =>
            {
                audio
            }
            PortPreview::Audio(_) => audio.gamma_multiply(0.6),
            PortPreview::Notes(_) => event,
        };
        let stroke = Stroke::new(scale.max(0.6), color);
        painter.line_segment([self.pin, center], stroke);
        painter.rect(
            self.rect,
            2.0 * scale,
            ui.visuals().panel_fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let line = |points: &[[f32; 2]]| {
            painter.add(egui::Shape::line(
                points
                    .iter()
                    .map(|&[x, y]| center + vec2(x, y) * scale)
                    .collect(),
                stroke,
            ));
        };
        match self.target {
            PortPreview::Audio(_) => {
                line(&[
                    [-4.0, 0.0],
                    [-2.0, -2.5],
                    [0.0, 0.0],
                    [2.0, 2.5],
                    [4.0, 0.0],
                ]);
            }
            PortPreview::Notes(_) => {
                line(&[[-4.0, 2.0], [0.0, 2.0]]);
                line(&[[-1.0, -2.0], [4.0, -2.0]]);
            }
        }
        ui.interact(self.rect, self.id, egui::Sense::hover())
            .on_hover_ui(|ui| {
                let request = match self.target {
                    PortPreview::Audio(endpoint) => {
                        let empty;
                        let previews = match &graph.audio_preview {
                            Some((port, previews)) if port == &endpoint => previews,
                            _ => {
                                empty = [
                                    AudioObservation::Spectrum(audio::SpectrumFeed::default()),
                                    AudioObservation::Spectrogram(None),
                                    AudioObservation::Oscilloscope(None),
                                    AudioObservation::Lissajous(None),
                                ];
                                &empty
                            }
                        };
                        let registered = graph.audio_observations.get(&endpoint);
                        let viewport = ui.ctx().content_rect();
                        let size = vec2(
                            ((viewport.width() - 40.0) / 2.0).clamp(64.0, PLOT_SIZE.x),
                            ((viewport.height() - 40.0) / 2.0 - 24.0).clamp(64.0, PLOT_SIZE.y),
                        );
                        for (row, previews) in previews.chunks(2).enumerate() {
                            ui.horizontal(|ui| {
                                for (column, preview) in previews.iter().enumerate() {
                                    let preview = registered
                                        .and_then(|views| {
                                            views.iter().find(|view| {
                                                discriminant(*view) == discriminant(preview)
                                            })
                                        })
                                        .unwrap_or(preview);
                                    ui.push_id((row, column), |ui| {
                                        ui.vertical(|ui| show_audio(ui, preview, size));
                                    });
                                }
                            });
                        }
                        PreviewTarget::Audio(endpoint)
                    }
                    PortPreview::Notes(track) => {
                        let notes = graph
                            .note_preview
                            .as_ref()
                            .filter(|(id, _)| id == &track)
                            .map(|(_, notes)| notes);
                        ui.label("Note Flow");
                        crate::note_flow::plot(ui, notes, PLOT_SIZE);
                        PreviewTarget::Notes(track)
                    }
                };
                graph.preview_request.set(Some(request));
            });
    }
}

fn show_audio(ui: &mut Ui, preview: &AudioObservation, size: egui::Vec2) {
    match preview {
        AudioObservation::Spectrum(feed) => {
            ui.label("Spectrum");
            let frame = feed.latest();
            let spectrum = frame.as_deref().map(|frame| frame.view());
            crate::spectrum::plot(ui, spectrum.as_ref(), size);
        }
        AudioObservation::Spectrogram(frame) => {
            ui.label("Spectrogram");
            let columns = frame.as_deref().map_or_else(Vec::new, |frame| frame.bins());
            let spectrogram = frame.as_deref().map(|frame| frame.view(&columns));
            crate::spectrogram::plot(ui, spectrogram.as_ref(), &[], size);
        }
        AudioObservation::Oscilloscope(frame) => {
            ui.label("Oscilloscope");
            let waveform = frame.as_deref().map(|frame| frame.view());
            crate::scope::plot(ui, waveform.as_ref(), size);
        }
        AudioObservation::Lissajous(frame) => {
            ui.label("Lissajous");
            let samples = frame.as_deref().map_or(&[][..], |frame| &frame.samples);
            crate::lissajous::plot(ui, samples, size);
        }
    }
}
