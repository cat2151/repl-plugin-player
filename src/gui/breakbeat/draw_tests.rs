//! `builtin/breakbeat` drawn headless through the app's loader, with buffers made here: the
//! rows it draws, a click area per slice and the buffer each click asks to preview.
mod asks;

use super::{Asked, Buffers, show};
use crate::extension::{
    BREAKBEAT, Extensions,
    tests::{context, frame},
};
use eframe::egui::{self, Color32, Event, Modifiers, PointerButton, Pos2, Rect, epaint::Shape};
use midly::{
    Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    num::{u4, u7, u15, u24, u28},
};
use repl_extension_api::Frame;
use std::sync::Arc;

const RATE: u32 = 1000;

/// An SMF of `keys` a beat apart from tick 0, each half a beat long, at `tempo`
/// microseconds a beat, ending after the fourth beat.
fn smf(keys: &[u8], tempo: u32) -> Vec<u8> {
    let event = |delta, kind| TrackEvent {
        delta: u28::new(delta),
        kind,
    };
    let note = |delta, key: u8, vel: u8| {
        event(
            delta,
            TrackEventKind::Midi {
                channel: u4::new(0),
                message: MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(vel),
                },
            },
        )
    };
    let mut track = vec![event(
        0,
        TrackEventKind::Meta(MetaMessage::Tempo(u24::new(tempo))),
    )];
    for (index, &key) in keys.iter().enumerate() {
        track.push(note(if index == 0 { 0 } else { 240 }, key, 100));
        track.push(note(240, key, 0));
    }
    track.push(event(240, TrackEventKind::Meta(MetaMessage::EndOfTrack)));
    let smf = Smf {
        header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(480))),
        tracks: vec![track],
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).unwrap();
    bytes
}

/// A stereo WAV of `frames` frames of a decaying burst.
fn wav(frames: usize) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut bytes, spec).unwrap();
    for frame in 0..frames {
        let value = (frame as f32 * 0.7).sin() * (-(frame as f32) / 100.0).exp();
        writer.write_sample(value).unwrap();
        writer.write_sample(-value).unwrap();
    }
    writer.finalize().unwrap();
    bytes.into_inner()
}

/// The buffers of the breakbeat snippet: four slices of the drum render played in reverse.
fn buffers() -> Vec<(String, Arc<Vec<u8>>)> {
    let sfz: String = (0..4)
        .map(|i| {
            format!(
                "<region> sample=slice-0{i}.wav key={} transpose=3 tune=16\n",
                48 + i
            )
        })
        .collect();
    let mut buffers = vec![
        ("chop.mid".to_owned(), smf(&[51, 50, 49, 48], 416_667)),
        ("chop.sfz".to_owned(), sfz.into_bytes()),
        ("drum.mid".to_owned(), smf(&[36, 38, 42, 38], 500_000)),
        ("drum.wav".to_owned(), wav(2000)),
        ("result.wav".to_owned(), wav(1667)),
    ];
    buffers.extend((0..4).map(|i| (format!("slice-0{i}.wav"), wav(500))));
    buffers.sort();
    let buffers = buffers.into_iter();
    buffers
        .map(|(name, bytes)| (name, Arc::new(bytes)))
        .collect()
}

fn base() -> Frame<'static> {
    Frame {
        step_sequencer: None,
        pattern_song: None,
        active_notes: &[],
        range: None,
        language: "ja",
        audio: None,
        clips: None,
        tracks: None,
        signal_graph: None,
        voicevox: None,
        audio_comparison: None,
        buffers: None,
    }
}

struct Pane {
    ctx: egui::Context,
    extensions: Extensions,
    buffers: Vec<(String, Arc<Vec<u8>>)>,
}

impl Pane {
    fn new() -> Self {
        Self {
            ctx: context(),
            extensions: Extensions::default(),
            buffers: buffers(),
        }
    }

    /// One frame; the shapes and what the frame's click asks.
    fn draw(&mut self, previewing: Option<&str>, events: Vec<Event>) -> (Vec<Shape>, Asked) {
        self.draw_making(previewing, None, events)
    }

    /// One frame while a making has not made `unmade` again (`None`: no making runs).
    fn draw_making(
        &mut self,
        previewing: Option<&str>,
        unmade: Option<&[String]>,
        events: Vec<Event>,
    ) -> (Vec<Shape>, Asked) {
        let mut clicked = Asked::default();
        let generation = self.buffers.len() as u64;
        let shapes = frame(&self.ctx, 0.0, events, |ui| {
            let buffers = Buffers {
                generation,
                buffers: &self.buffers,
                previewing,
                making: unmade,
            };
            clicked = show(&mut self.extensions, ui, BREAKBEAT, base(), buffers);
        });
        (shapes, clicked)
    }

    /// The buffer a click at `at` asks to preview.
    fn click(&mut self, at: Pos2) -> Option<String> {
        self.click_asks(at, PointerButton::Primary).preview
    }

    fn click_asks(&mut self, at: Pos2, button: PointerButton) -> Asked {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut clicked = Asked::default();
        for event in [Event::PointerMoved(at), press(true), press(false)] {
            let asked = self.draw(None, vec![event]).1;
            clicked.preview = clicked.preview.or(asked.preview);
            clicked.browse = clicked.browse.or(asked.browse);
        }
        clicked
    }
}

/// Each drawn text with its top left, top to bottom.
fn labels(shapes: &[Shape]) -> Vec<(String, Pos2)> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos)),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    found
}

fn label(shapes: &[Shape], name: &str) -> Pos2 {
    let labels = labels(shapes);
    labels.into_iter().find(|(text, _)| text == name).unwrap().1
}

/// The filled rectangles of `height`, left to right, with their colors.
fn blocks(shapes: &[Shape], height: f32) -> Vec<(Rect, Color32)> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if (rect.rect.height() - height).abs() < 0.5 => {
                Some((rect.rect, rect.fill))
            }
            _ => None,
        })
        .filter(|(_, fill)| fill.a() == 255)
        .collect();
    found.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
    found
}

/// The rectangles framed with the previewing stroke.
fn framed(shapes: &[Shape]) -> Vec<Rect> {
    let strokes = shapes.iter().filter_map(|shape| match shape {
        Shape::Rect(rect) if rect.stroke.width == 2.0 => Some(rect.rect),
        _ => None,
    });
    strokes.collect()
}

#[test]
fn the_rows_slices_and_reordered_notes_are_drawn_and_a_click_asks_for_a_preview() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, clicked) = pane.draw(None, vec![]);
    assert_eq!(clicked, Asked::default());
    let names: Vec<String> = labels(&shapes).into_iter().map(|(text, _)| text).collect();
    assert_eq!(
        names,
        [
            "drum kit",
            "effect",
            "drum pattern",
            "drum.mid",
            "drum.wav",
            "chop.mid",
            "result.wav"
        ]
    );

    // One block per slice between the drum render and the reordered phrase, on its time.
    let slices = blocks(&shapes, 24.0);
    assert_eq!(slices.len(), 4, "{slices:?}");
    let (wav, chop) = (label(&shapes, "drum.wav"), label(&shapes, "chop.mid"));
    assert!(
        slices
            .iter()
            .all(|(rect, _)| rect.top() > wav.y && rect.bottom() < chop.y)
    );
    let width = slices[3].0.right() - slices[0].0.left();
    assert!(
        slices
            .iter()
            .all(|(rect, _)| (rect.width() - width / 4.0).abs() < 3.0)
    );

    // The reordered phrase plays the slices back to front, in their colors.
    let notes: Vec<Color32> = blocks(&shapes, 7.0)
        .into_iter()
        .filter(|(rect, _)| rect.top() > chop.y)
        .map(|(_, fill)| fill)
        .collect();
    let reversed: Vec<Color32> = slices.iter().rev().map(|(_, fill)| *fill).collect();
    assert_eq!(notes, reversed);

    let centers: Vec<Pos2> = slices.iter().map(|(rect, _)| rect.center()).collect();
    for (index, center) in centers.into_iter().enumerate() {
        assert_eq!(pane.click(center), Some(format!("slice-0{index}.wav")));
    }
    let below = |at: Pos2| at + egui::vec2(60.0, 20.0);
    assert_eq!(
        pane.click(below(label(&shapes, "drum.mid"))).as_deref(),
        Some("drum.wav")
    );
    assert_eq!(
        pane.click(below(label(&shapes, "drum.wav"))).as_deref(),
        Some("drum.wav")
    );
    assert_eq!(pane.click(below(chop)).as_deref(), Some("result.wav"));
    assert_eq!(
        pane.click(below(label(&shapes, "result.wav"))).as_deref(),
        Some("result.wav")
    );
}

#[test]
fn the_buffer_previewing_is_framed() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(Some("result.wav"), vec![]);
    // The result and the phrase it was rendered from, whose click plays the same.
    let framed_rows = framed(&shapes);
    assert_eq!(framed_rows.len(), 2, "{framed_rows:?}");
    for (row, name) in framed_rows.iter().zip(["chop.mid", "result.wav"]) {
        assert!(row.contains(label(&shapes, name)), "{name}");
    }

    let (shapes, _) = pane.draw(Some("slice-02.wav"), vec![]);
    let slices = blocks(&shapes, 24.0);
    assert_eq!(framed(&shapes), [slices[2].0]);

    let (shapes, _) = pane.draw(None, vec![]);
    assert!(framed(&shapes).is_empty());
}

/// The frames of the rows, top to bottom, with their colors.
fn row_frames(shapes: &[Shape]) -> Vec<(Rect, Color32)> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect)
                if rect.stroke.width == 1.0 && [40.0, 56.0, 24.0].contains(&rect.rect.height()) =>
            {
                Some((rect.rect, rect.stroke.color))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.top().total_cmp(&b.0.top()));
    found
}

fn colors(frames: &[(Rect, Color32)]) -> Vec<Color32> {
    frames.iter().map(|(_, color)| *color).collect()
}

#[test]
fn while_making_every_row_has_a_frame_of_its_own_color() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let idle = colors(&row_frames(&shapes));
    assert_eq!(idle.len(), 4, "the slices have no row frame: {idle:?}");
    assert!(idle.iter().all(|c| *c == idle[0]));

    // Everything made again: the slices' row framed too, every frame in the making's color.
    let (shapes, _) = pane.draw_making(None, Some(&[]), vec![]);
    let made = colors(&row_frames(&shapes));
    assert_eq!(made.len(), 5, "{made:?}");
    assert!(made.iter().all(|c| *c == made[0] && *c != idle[0]));
    assert_eq!(blocks(&shapes, 24.0).len(), 4);

    // Only the drum phrase made again: the rest are frames of a third color with no contents.
    let unmade: Vec<String> = pane
        .buffers
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| name != "drum.mid")
        .collect();
    let (shapes, _) = pane.draw_making(None, Some(&unmade), vec![]);
    let frames = colors(&row_frames(&shapes));
    assert_eq!(frames[0], made[0]);
    assert_eq!(frames.len(), 5, "{frames:?}");
    assert!(frames[1..].iter().all(|c| *c == frames[1]));
    assert!(frames[1] != idle[0] && frames[1] != made[0]);
    assert!(blocks(&shapes, 24.0).is_empty());
    let lines = shapes
        .iter()
        .filter(|s| matches!(s, Shape::LineSegment { .. }))
        .count();
    assert_eq!(lines, 0, "no waveform is drawn");
    let names: Vec<String> = labels(&shapes).into_iter().map(|(text, _)| text).collect();
    assert_eq!(
        names,
        [
            "drum kit",
            "effect",
            "drum pattern",
            "drum.mid",
            "drum.wav",
            "chop.mid",
            "result.wav"
        ]
    );

    // A preview still has its frame.
    let (shapes, _) = pane.draw_making(Some("result.wav"), Some(&[]), vec![]);
    assert_eq!(framed(&shapes).len(), 2);
}

#[test]
fn rows_not_made_yet_have_their_places_while_making() {
    let mut pane = Pane::new();
    pane.buffers.retain(|(name, _)| name == "drum.mid");
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    assert_eq!(row_frames(&shapes).len(), 1);
    let (shapes, _) = pane.draw_making(None, Some(&[]), vec![]);
    let frames = row_frames(&shapes);
    let heights: Vec<f32> = frames.iter().map(|(rect, _)| rect.height()).collect();
    assert_eq!(heights, [40.0, 56.0, 24.0, 40.0, 56.0]);
    let colors = colors(&frames);
    assert!(
        colors[1..]
            .iter()
            .all(|c| *c == colors[1] && *c != colors[0])
    );
}

/// The buffers a run of the snippet left in a `debug-buffers` dir, drawn: a block per slice
/// file and the four named rows.
#[test]
#[ignore = "Set RPP_BREAKBEAT_BUFFERS to a debug-buffers dir the snippet wrote"]
fn buffers_the_snippet_wrote_are_drawn() {
    let directory = std::env::var("RPP_BREAKBEAT_BUFFERS").unwrap();
    let mut buffers: Vec<(String, Arc<Vec<u8>>)> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, Arc::new(std::fs::read(entry.path()).unwrap()))
        })
        .collect();
    buffers.sort();
    let slices = buffers
        .iter()
        .filter(|(name, _)| name.starts_with("slice-"))
        .count();
    let expected = [
        "drum kit",
        "effect",
        "drum pattern",
        "drum.mid",
        "drum.wav",
        "chop.mid",
        "result.wav",
    ];
    let mut pane = Pane {
        buffers,
        ..Pane::new()
    };
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let names: Vec<String> = labels(&shapes).into_iter().map(|(text, _)| text).collect();
    assert_eq!(names, expected);
    assert_eq!(blocks(&shapes, 24.0).len(), slices);
}
