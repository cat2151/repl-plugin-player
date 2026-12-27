//! What the E2E reads: where the Track Overview draws beats, rows, its zoom bar, minimap and
//! playhead, and the transport and notes the engine reports.
use crate::e2e_script::Script;
use crate::gui::dock::harness::{DEFAULT, Harness};
use eframe::egui::{Color32, Rect, Shape};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The Song's color of place 0 (`pattern_card::color`), which track 0 has.
const FIRST: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);
const MINIMAP: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const MINIMAP_GROUND: Color32 = Color32::from_gray(28);
const PLAYHEAD: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);
/// The song's length in beats, which track 0's one clip spans.
const SONG: f32 = 32.0;

#[derive(Debug)]
pub(super) struct Shown {
    /// x of beat 0 and px a beat.
    origin: f32,
    scale: f32,
    /// The middle height of each track's row, by track.
    pub rows: Vec<f32>,
    /// Where the rows show: track 0's lane ground.
    pub view: Rect,
    pub top_bar: Rect,
    pub minimap: Rect,
    /// x of the playhead's line over the rows.
    pub playhead: Option<f32>,
}

impl Shown {
    pub fn read(harness: &Harness) -> Result<Self, String> {
        let mut shapes = vec![];
        for clipped in harness.shapes() {
            flatten(&clipped.shape, &mut shapes);
        }
        let rects = |pick: &dyn Fn(&eframe::epaint::RectShape) -> bool| -> Vec<Rect> {
            (shapes.iter())
                .filter_map(|shape| match shape {
                    Shape::Rect(rect) if pick(rect) => Some(rect.rect),
                    _ => None,
                })
                .collect()
        };
        let frame = FIRST.gamma_multiply(0.8);
        let clip = *rects(&|r| r.stroke.color == frame && r.stroke.width > 0.0)
            .first()
            .ok_or("Track 0's clip is not drawn")?;
        let rows: Vec<f32> = (0..)
            .map(|track| harness.text(&format!("Track {track}")))
            .take_while(Option::is_some)
            .flatten()
            .map(|label| label.top() + 20.0)
            .collect();
        // Wider than the name column's ground of the same color.
        let view = (rects(&|r| r.fill == FIRST.gamma_multiply(0.12)).into_iter())
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .ok_or("Track 0's lane is not drawn")?;
        let top_bar = harness.text("zoom").ok_or("No zoom bar")?;
        let shown = *rects(&|r| r.stroke.color == MINIMAP && r.stroke.width > 0.0)
            .first()
            .ok_or("No minimap frame")?;
        let minimap = (rects(&|r| r.fill == MINIMAP_GROUND).into_iter())
            .find(|r| r.contains(shown.center()))
            .ok_or("No minimap")?;
        let playhead = shapes.iter().find_map(|shape| match shape {
            Shape::LineSegment { points, stroke }
                if stroke.color == PLAYHEAD && points[0].lerp(points[1], 0.5).y > view.top() =>
            {
                Some(points[0].x)
            }
            _ => None,
        });
        Ok(Self {
            origin: clip.left(),
            scale: clip.width() / SONG,
            rows,
            view,
            top_bar,
            minimap,
            playhead,
        })
    }

    pub fn x(&self, beat: f64) -> f32 {
        self.origin + beat as f32 * self.scale
    }

    pub fn beat(&self, x: f32) -> f64 {
        f64::from((x - self.origin) / self.scale)
    }
}

/// `shape` as the shapes it holds, and a mesh as a filled rect per quad: the pane draws its
/// notes as the quads of a mesh.
pub(in crate::gui::track_overview) fn flatten(shape: &Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(inner) => inner.iter().for_each(|s| flatten(s, out)),
        Shape::Mesh(mesh) => {
            for quad in mesh.vertices.as_chunks::<4>().0 {
                let rect = Rect::from_points(&quad.map(|v| v.pos));
                out.push(Shape::rect_filled(rect, 0.0, quad[0].color));
            }
        }
        other => out.push(other.clone()),
    }
}

/// The transport as `uapmd.timeline.getState()` gives it, in seconds.
#[derive(Debug)]
pub(super) struct Transport {
    pub playing: bool,
    pub playhead: f64,
    pub looping: Option<(f64, f64)>,
}

impl Transport {
    pub fn read(harness: &mut Harness, script: &Script) -> Result<Self, String> {
        let control = harness.editor.control.as_mut().unwrap();
        let text = control.eval(script.cell("transport")?, "E2E: track overview transport")?;
        let value: Value = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
        let rate = value["rate"].as_f64().ok_or(format!("No rate in {text}"))?;
        let state = &value["state"];
        let seconds = |name: &str| state[name].as_f64().map(|samples| samples / rate);
        let looping = match state["loopEnabled"].as_bool() {
            Some(true) => seconds("loopStartSamples").zip(seconds("loopEndSamples")),
            _ => None,
        };
        Ok(Self {
            playing: (state["isPlaying"].as_bool()).ok_or(format!("No isPlaying in {text}"))?,
            playhead: seconds("playheadSamples").ok_or(format!("No playhead in {text}"))?,
            looping,
        })
    }

    /// Whether it loops from `start` to `end` seconds, within a millisecond.
    pub fn loops(&self, (start, end): (f64, f64)) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 0.001;
        self.looping
            .is_some_and(|(from, to)| near(from, start) && near(to, end))
    }
}

/// The Note Ons track 0's instrument received since the trace started, in order.
pub(super) fn notes(harness: &mut Harness, script: &Script) -> Result<Vec<u8>, String> {
    let control = harness.editor.control.as_mut().unwrap();
    let text = control.eval(script.cell("melody notes")?, "E2E: melody notes")?;
    // A cell gives a number as `60.0`.
    let notes: Vec<f64> = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
    Ok(notes.into_iter().map(|note| note as u8).collect())
}

/// Reads the timeline again and draws a frame, 20 ms after the last.
pub(super) fn frame(harness: &mut Harness) {
    harness.editor.refresh_timeline();
    harness.frame(DEFAULT, vec![]);
    crate::frame_monitor::beat();
    std::thread::sleep(Duration::from_millis(20));
}

/// Draws frames until `done`, for at most four seconds.
pub(super) fn wait(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    mut done: impl FnMut(&Harness, &Transport) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let transport = Transport::read(harness, script)?;
        if done(harness, &transport) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("Waiting for {what}: {transport:?}"));
        }
        frame(harness);
    }
}
