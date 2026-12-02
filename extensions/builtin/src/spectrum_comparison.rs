use crate::spectrum::{self, Axes, MAX_HZ, MIN_HZ};
use eframe::egui::{self, epaint::Mesh, Color32, Pos2, Shape, Stroke, Ui, Vec2};
use repl_extension_api::{audio::SpectrumPair, Frame};

pub(super) const ORANGE: Color32 = Color32::from_rgb(253, 151, 31);
pub(super) const BLUE: Color32 = Color32::from_rgb(102, 217, 239);
const PRE: Color32 = Color32::from_gray(145);
const POST: Color32 = Color32::from_rgb(92, 95, 105);
const ZERO: Color32 = Color32::from_gray(150);

pub fn show_overlay(ui: &mut Ui, frame: &Frame) {
    let pair = super::audio_comparison::select(ui, frame).and_then(|frame| frame.spectra.as_ref());
    plot_overlay(ui, pair, ui.available_size());
}

pub fn show_delta(ui: &mut Ui, frame: &Frame) {
    let pair = super::audio_comparison::select(ui, frame).and_then(|frame| frame.spectra.as_ref());
    plot_delta(ui, pair, ui.available_size());
}

pub(super) fn plot_overlay(ui: &mut Ui, pair: Option<&SpectrumPair>, size: Vec2) {
    let Some(axis) = spectrum::axes(ui, size, max_hz(pair), spectrum::DBFS_TICKS, "dBFS") else {
        return;
    };
    let Some(pair) = pair else {
        return;
    };
    let painter = axis.painter.with_clip_rect(axis.rect);
    let mut pre = Mesh::default();
    let mut difference = Mesh::default();
    let mut post = Vec::new();
    let mut previous = None;
    for bin in bins(pair, &axis) {
        post.push(egui::pos2(bin.x, axis.y(bin.post)));
        if let Some(last) = previous {
            band(
                &mut pre,
                last,
                bin,
                axis.rect.bottom(),
                |bin| axis.y(bin.pre),
                PRE,
            );
            segments(last, bin, |left, right, color| {
                strip(
                    &mut difference,
                    [
                        egui::pos2(left.x, axis.y(left.pre)),
                        egui::pos2(right.x, axis.y(right.pre)),
                    ],
                    [
                        egui::pos2(left.x, axis.y(left.post)),
                        egui::pos2(right.x, axis.y(right.post)),
                    ],
                    color,
                );
            });
        }
        previous = Some(bin);
    }
    painter.add(Shape::mesh(pre));
    painter.add(Shape::mesh(difference));
    painter.add(Shape::line(post, Stroke::new(2.7, POST)));
}

pub(super) fn plot_delta(ui: &mut Ui, pair: Option<&SpectrumPair>, size: Vec2) {
    let Some(axis) = spectrum::axes(ui, size, max_hz(pair), &[100, 50, 0, -50, -100], "dB") else {
        return;
    };
    let painter = axis.painter.with_clip_rect(axis.rect);
    painter.hline(axis.rect.x_range(), axis.y(0.0), Stroke::new(1.0, ZERO));
    let Some(pair) = pair else {
        return;
    };
    let mut previous = None;
    for bin in bins(pair, &axis) {
        if let Some(last) = previous {
            segments(last, bin, |left, right, color| {
                painter.line_segment(
                    [
                        egui::pos2(left.x, axis.y(left.delta())),
                        egui::pos2(right.x, axis.y(right.delta())),
                    ],
                    Stroke::new(1.5, color),
                );
            });
        }
        previous = Some(bin);
    }
}

fn max_hz(pair: Option<&SpectrumPair>) -> f32 {
    pair.map_or(MAX_HZ, |pair| MAX_HZ.min(pair.pre.sample_rate as f32 / 2.0))
}

#[derive(Clone, Copy)]
struct Bin {
    x: f32,
    pre: f32,
    post: f32,
}

impl Bin {
    fn delta(self) -> f32 {
        self.post - self.pre
    }
}

fn bins<'a>(pair: &'a SpectrumPair, axis: &'a Axes) -> impl Iterator<Item = Bin> + 'a {
    let fft_size = (pair.pre.bins.len().saturating_sub(1) * 2).max(1);
    let bin_hz = pair.pre.sample_rate as f32 / fft_size as f32;
    pair.pre
        .bins
        .iter()
        .zip(&pair.post.bins)
        .enumerate()
        .filter_map(move |(i, (pre, post))| {
            let hz = i as f32 * bin_hz;
            (MIN_HZ..=axis.max_hz).contains(&hz).then(|| Bin {
                x: axis.x(hz),
                pre: pre[0].max(pre[1]),
                post: post[0].max(post[1]),
            })
        })
}

/// Split a crossing at zero so the positive and negative areas meet at the interpolated bin.
fn segments(left: Bin, right: Bin, mut draw: impl FnMut(Bin, Bin, Color32)) {
    let (a, b) = (left.delta(), right.delta());
    if a == 0.0 && b == 0.0 {
        return;
    }
    let color = |delta: f32| if delta > 0.0 { ORANGE } else { BLUE };
    if a * b < 0.0 {
        let t = a / (a - b);
        let level = egui::lerp(left.pre..=right.pre, t);
        let cross = Bin {
            x: egui::lerp(left.x..=right.x, t),
            pre: level,
            post: level,
        };
        draw(left, cross, color(a));
        draw(cross, right, color(b));
    } else {
        draw(left, right, color(a + b));
    }
}

fn band(
    mesh: &mut Mesh,
    left: Bin,
    right: Bin,
    floor: f32,
    y: impl Fn(Bin) -> f32,
    color: Color32,
) {
    strip(
        mesh,
        [egui::pos2(left.x, floor), egui::pos2(right.x, floor)],
        [egui::pos2(left.x, y(left)), egui::pos2(right.x, y(right))],
        color,
    );
}

fn strip(mesh: &mut Mesh, a: [Pos2; 2], b: [Pos2; 2], color: Color32) {
    let start = mesh.vertices.len() as u32;
    for pos in [a[0], a[1], b[1], b[0]] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(start, start + 1, start + 2);
    mesh.add_triangle(start, start + 2, start + 3);
}
