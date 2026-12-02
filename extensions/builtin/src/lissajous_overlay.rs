use super::{
    audio_comparison, lissajous,
    spectrum_comparison::{BLUE, ORANGE},
};
use eframe::egui::{self, Color32, Stroke, Ui, Vec2};
use repl_extension_api::{audio::LissajousFrame, Frame};

const GRAY: Color32 = Color32::from_gray(150);
const DARK_GRAY: Color32 = Color32::from_gray(84);
const WIDTH_TOLERANCE: f64 = 0.01;

pub fn show(ui: &mut Ui, frame: &Frame) {
    let pair = audio_comparison::select(ui, frame).map(|frame| &frame.lissajous);
    let size = egui::vec2(ui.available_width(), ui.available_height().max(100.0));
    plot(ui, pair, size);
}

pub(super) fn plot(ui: &mut Ui, pair: Option<&[LissajousFrame; 2]>, size: Vec2) {
    let Some([pre, post]) = pair else {
        lissajous::plot_traces(ui, size, &[]);
        return;
    };
    let change = width(&pre.samples)
        .zip(width(&post.samples))
        .map_or(0.0, |(pre, post)| post - pre);
    let (pre_color, post_color) = if change > WIDTH_TOLERANCE {
        (GRAY, ORANGE)
    } else if change < -WIDTH_TOLERANCE {
        (GRAY, BLUE)
    } else {
        (DARK_GRAY, GRAY)
    };
    let mut traces = [
        (pre.samples.as_slice(), Stroke::new(2.5, pre_color)),
        (post.samples.as_slice(), Stroke::new(1.25, post_color)),
    ];
    // Keep the pre trace visible when the post signal spreads outward.
    if post_color == ORANGE {
        traces.swap(0, 1);
    }
    lissajous::plot_traces(ui, size, &traces);
}

/// Side RMS as a fraction of total RMS in the rotated Mid/Side coordinates.
fn width(samples: &[[f32; 2]]) -> Option<f64> {
    let (mid, side) = samples.iter().fold((0.0, 0.0), |(mid, side), &[l, r]| {
        if l.is_finite() && r.is_finite() {
            let (l, r) = (f64::from(l), f64::from(r));
            (mid + (l + r).powi(2), side + (r - l).powi(2))
        } else {
            (mid, side)
        }
    });
    let total = mid + side;
    (total > 0.0).then(|| (side / total).sqrt())
}
