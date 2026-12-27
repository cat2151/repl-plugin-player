//! `builtin/spectrogram` drawn headless through the app's loader.
use crate::extension::Extensions;
use crate::extension::tests::context;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, epaint::ImageData};
use repl_extension_api::{
    Frame,
    audio::{AudioPane, Direction, Endpoint, Source, Spectrogram},
};
use std::cell::Cell;

const GUIDE: Color32 = Color32::from_rgba_premultiplied(150, 150, 150, 150);
const BACKGROUND: Color32 = Color32::from_rgb(14, 16, 24);
const GUIDE_ON: &[&str] = &["☰", "Horizontal guide"];

struct Drawn {
    shapes: Vec<Shape>,
    image: Option<egui::ColorImage>,
}

/// 100 columns at 40960 Hz (10 Hz bins); only the newest has a 0 dBFS peak at 440 Hz.
/// Before the drawn frame, clicks each text of `clicks` in turn.
fn draw(pitches: &[u8], clicks: &[&str]) -> Drawn {
    let ctx = context();
    let mut extensions = Extensions::default();
    let sources = [Source {
        endpoint: Endpoint {
            track_id: "t".into(),
            node_id: Some("n".into()),
            direction: Direction::Output,
            bus: 0,
        },
        label: "Track 0".into(),
    }];
    let mut bins = vec![[-100.0_f32; 2]; 2049];
    bins[44] = [-100.0, 0.0];
    let mut columns: Vec<Option<&[[f32; 2]]>> = vec![None; 99];
    columns.push(Some(&bins));
    let selected = Cell::new(Some(0));
    let mut run = |events: Vec<egui::Event>| {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let data = Frame {
                        step_sequencer: None,
                        pattern_song: None,
                        pattern_sequencer: None,
                        active_notes: &[],
                        range: None,
                        language: "en",
                        audio: Some(AudioPane {
                            sources: &sources,
                            selected: &selected,
                            waveform: None,
                            spectrum: None,
                            lissajous: None,
                            spectrogram: Some(Spectrogram {
                                columns: &columns,
                                newest: 100,
                                sample_rate: 40_960,
                            }),
                            pitches,
                        }),
                        tracks: None,
                        signal_graph: None,
                        voicevox: None,
                        buffers: None,
                        audio_comparison: None,
                        clips: None,
                    };
                    extensions.show("builtin/spectrogram", ui, &data);
                });
            },
        );
        let mut shapes = vec![];
        for clipped in output.shapes.clone() {
            flatten(clipped.shape, &mut shapes);
        }
        (output, shapes)
    };
    let (mut output, mut shapes) = run(vec![]);
    for needle in clicks {
        let at = text(&shapes, needle).center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
            vec![],
        ] {
            output.drop_without_applying_deltas();
            (output, shapes) = run(events);
        }
    }
    let image = output
        .textures_delta
        .set
        .values()
        .flatten()
        .find_map(|delta| match &delta.image {
            ImageData::Color(image) if image.width() == 100 => Some((**image).clone()),
            _ => None,
        });
    output.drop_without_applying_deltas();
    Drawn { shapes, image }
}

fn flatten(shape: Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(inner) => inner.into_iter().for_each(|s| flatten(s, out)),
        other => out.push(other),
    }
}

fn text(shapes: &[Shape], needle: &str) -> Rect {
    shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == needle => {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {needle:?}"))
}

fn note(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// The rect the spectrogram image fills.
fn plot(shapes: &[Shape]) -> Rect {
    shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .expect("no spectrogram image")
}

fn guides(shapes: &[Shape]) -> Vec<f32> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if stroke.color == GUIDE => Some(points[0].y),
            _ => None,
        })
        .collect();
    found.sort_by(f32::total_cmp);
    found
}

/// The newest column is the right edge, and a peak lands on its pitch's row of the
/// logarithmic axis.
#[test]
fn newest_peak_is_drawn_at_the_right_edge_on_its_pitch_row() {
    let drawn = draw(&[], &[]);
    let plot = plot(&drawn.shapes);
    let image = drawn.image.expect("no spectrogram texture");
    let rows = image.height();
    assert_eq!(rows, plot.height().round() as usize);
    let (low, high) = (note(20.0), note(20_000.0));
    let row = ((high - 69.0) / (high - low) * rows as f32) as usize;
    let brightest = (0..rows)
        .max_by_key(|&y| {
            let pixel = image.pixels()[y * 100 + 99];
            u16::from(pixel.r()) + u16::from(pixel.g()) + u16::from(pixel.b())
        })
        .unwrap();
    assert!(brightest.abs_diff(row) <= 1, "{brightest} vs {row}");
    assert!((0..rows).all(|y| image.pixels()[y * 100] == BACKGROUND));
}

/// Guide lines start off; turned on from the ☰ menu, they are drawn only at the track's
/// pitches. C4 is labelled on the keys.
#[test]
fn guides_follow_the_pitches_of_the_track_and_c4_is_labelled() {
    assert!(guides(&draw(&[60, 72], &[]).shapes).is_empty());
    let drawn = draw(&[60, 72], GUIDE_ON);
    let plot = plot(&drawn.shapes);
    let lines = guides(&drawn.shapes);
    assert_eq!(lines.len(), 2, "{lines:?}");
    let (low, high) = (note(20.0), note(20_000.0));
    let octave = 12.0 * plot.height() / (high - low);
    assert!((lines[1] - lines[0] - octave).abs() < 0.5, "{lines:?}");
    let y60 = plot.bottom() - (60.0 - low) / (high - low) * plot.height();
    assert!((lines[1] - y60).abs() < 0.5, "{lines:?} {y60}");
    assert!(guides(&draw(&[], GUIDE_ON).shapes).is_empty());
    let c4 = drawn.shapes.iter().any(|shape| match shape {
        Shape::Text(text) => text.galley.text() == "C4" && text.pos.x < plot.left(),
        _ => false,
    });
    assert!(c4);
}
