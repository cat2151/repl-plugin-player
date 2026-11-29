//! Spectrum pane, adapted from cat-plugin-player 82091dc `shared/spectrum_ui.rs`.
//! Hybrid frequency axis: logarithmic below 1 kHz, linear above it.
use eframe::egui;
use repl_extension_api::{audio::Spectrum, Frame};

const MIN_HZ: f32 = 20.0;
const SPLIT_HZ: f32 = 1_000.0;
const MAX_HZ: f32 = 20_000.0;
const FLOOR_DB: f32 = -100.0;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let spectrum = crate::audio_input::select(ui, frame).and_then(|audio| audio.spectrum.as_ref());
    plot(ui, spectrum);
}

fn plot(ui: &mut egui::Ui, frame: Option<&Spectrum>) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ui.available_height().max(100.0)),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(15, 20, 24));
    let plot = egui::Rect::from_min_max(
        rect.min + egui::vec2(36.0, 8.0),
        rect.max - egui::vec2(12.0, 23.0),
    );
    if !plot.is_positive() {
        return;
    }
    let max_hz = frame.map_or(MAX_HZ, |f| MAX_HZ.min(f.sample_rate as f32 / 2.0));
    if max_hz <= MIN_HZ {
        return;
    }
    let x = |hz| plot.left() + frequency_position(hz, max_hz) * plot.width();
    let y =
        |db: f32| plot.bottom() - (db.clamp(FLOOR_DB, 0.0) - FLOOR_DB) / -FLOOR_DB * plot.height();
    let grid = egui::Stroke::new(1.0_f32, egui::Color32::from_gray(45));
    let font = egui::FontId::proportional(10.0);
    for db in [0, -20, -40, -60, -80, -100] {
        painter.line_segment(
            [
                egui::pos2(plot.left(), y(db as f32)),
                egui::pos2(plot.right(), y(db as f32)),
            ],
            grid,
        );
        painter.text(
            egui::pos2(plot.left() - 4.0, y(db as f32)),
            egui::Align2::RIGHT_CENTER,
            db.to_string(),
            font.clone(),
            egui::Color32::GRAY,
        );
    }
    painter.text(
        rect.min + egui::vec2(2.0, 2.0),
        egui::Align2::LEFT_TOP,
        "dBFS",
        font.clone(),
        egui::Color32::GRAY,
    );
    let mut last_label = f32::NEG_INFINITY;
    for (hz, label) in [
        (20.0, "20"),
        (50.0, "50"),
        (100.0, "100"),
        (200.0, "200"),
        (500.0, "500"),
        (1_000.0, "1k"),
        (5_000.0, "5k"),
        (10_000.0, "10k"),
        (15_000.0, "15k"),
        (20_000.0, "20k"),
    ] {
        if hz > max_hz {
            continue;
        }
        let position = x(hz);
        painter.line_segment(
            [
                egui::pos2(position, plot.top()),
                egui::pos2(position, plot.bottom()),
            ],
            grid,
        );
        if position - last_label >= 28.0 {
            painter.text(
                egui::pos2(position, plot.bottom() + 3.0),
                egui::Align2::CENTER_TOP,
                label,
                font.clone(),
                egui::Color32::GRAY,
            );
            last_label = position;
        }
    }
    painter.text(
        egui::pos2(plot.right(), rect.bottom()),
        egui::Align2::RIGHT_BOTTOM,
        "Hz",
        font,
        egui::Color32::GRAY,
    );
    let Some(frame) = frame.filter(|frame| frame.bins.len() >= 2) else {
        return;
    };
    let bin_hz = frame.sample_rate as f32 / ((frame.bins.len() - 1) * 2) as f32;
    let painter = painter.with_clip_rect(plot);
    for (channel, color) in [egui::Color32::LIGHT_GREEN, egui::Color32::LIGHT_BLUE]
        .into_iter()
        .enumerate()
    {
        // Keep the largest bin per screen column so narrow harmonics remain
        // visible when the high-frequency linear region compresses bins.
        let mut points: Vec<egui::Pos2> = Vec::new();
        let mut previous_column = None;
        for (i, bin) in frame.bins.iter().enumerate().skip(1) {
            let hz = i as f32 * bin_hz;
            if !(MIN_HZ..=max_hz).contains(&hz) {
                continue;
            }
            let position = egui::pos2(x(hz), y(bin[channel]));
            let column = position.x.floor() as i32;
            if previous_column == Some(column) {
                let last = points.last_mut().unwrap();
                last.y = last.y.min(position.y);
            } else {
                points.push(position);
                previous_column = Some(column);
            }
        }
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.0_f32, color)));
    }
}

fn frequency_position(hz: f32, max_hz: f32) -> f32 {
    if max_hz <= SPLIT_HZ {
        return (hz / MIN_HZ).ln() / (max_hz / MIN_HZ).ln();
    }
    if hz <= SPLIT_HZ {
        0.5 * (hz / MIN_HZ).ln() / (SPLIT_HZ / MIN_HZ).ln()
    } else {
        0.5 + 0.5 * (hz - SPLIT_HZ) / (max_hz - SPLIT_HZ)
    }
}
