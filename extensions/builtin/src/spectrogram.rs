//! Spectra flow from right to left; the right edge is now. Frequency is logarithmic,
//! with piano keys on the left. The ☰ menu turns on, per pane, a line at each pitch the
//! selected source's track plays; it starts off.
use eframe::egui::{self, Color32, ColorImage, Rect, Stroke, TextureHandle, TextureOptions};
use repl_extension_api::{audio::Spectrogram, Frame};
use std::ops::RangeInclusive;

const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;
const FLOOR_DB: f32 = -100.0;
const KEYS: f32 = 28.0;
const MAX_ROWS: usize = 1024;
const BACKGROUND: Color32 = Color32::from_rgb(14, 16, 24);
const GUIDE: Color32 = Color32::from_rgba_premultiplied(150, 150, 150, 150);
/// dBFS from the floor to 0, as (position, color).
const PALETTE: [(f32, Color32); 5] = [
    (0.0, BACKGROUND),
    (0.4, Color32::from_rgb(40, 30, 120)),
    (0.65, Color32::from_rgb(180, 40, 140)),
    (0.85, Color32::from_rgb(250, 150, 40)),
    (1.0, Color32::from_rgb(255, 255, 210)),
];

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let guide_id = ui.scope_id().with("spectrogram-guide");
    let mut guide = ui
        .ctx()
        .data(|data| data.get_temp(guide_id).unwrap_or(false));
    let audio = ui
        .horizontal(|ui| {
            ui.menu_button("☰", |ui| {
                let label = if frame.language == "ja" {
                    "水平ガイド"
                } else {
                    "Horizontal guide"
                };
                ui.checkbox(&mut guide, label);
            });
            crate::audio_input::select(ui, frame)
        })
        .inner;
    ui.ctx().data_mut(|data| data.insert_temp(guide_id, guide));
    let pitches = if guide {
        audio.map_or(&[][..], |audio| audio.pitches)
    } else {
        &[]
    };
    let spectrogram = audio.and_then(|audio| audio.spectrogram.as_ref());
    let size = egui::vec2(ui.available_width(), ui.available_height().max(100.0));
    plot(ui, spectrogram, pitches, size);
}

pub(crate) fn plot(
    ui: &mut egui::Ui,
    spectrogram: Option<&Spectrogram>,
    pitches: &[u8],
    size: egui::Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BACKGROUND);
    let plot = Rect::from_min_max(rect.min + egui::vec2(KEYS, 0.0), rect.max);
    if !plot.is_positive() {
        return;
    }
    let sample_rate = spectrogram.map_or(2.0 * MAX_HZ, |s| s.sample_rate as f32);
    let (low, high) = (note(MIN_HZ), note(MAX_HZ.min(sample_rate / 2.0)));
    if high <= low {
        return;
    }
    let y = |pitch: f32| plot.bottom() - (pitch - low) / (high - low) * plot.height();
    if let Some(spectrogram) = spectrogram {
        let rows = (plot.height().round() as usize).clamp(1, MAX_ROWS);
        let id = ui.scope_id().with("spectrogram");
        let ring = ui.ctx().data_mut(|data| data.get_temp::<Ring>(id));
        let ring = update(ui.ctx(), ring, spectrogram, rows, low, high);
        let len = spectrogram.columns.len().max(1);
        // The oldest column is at the newest's ring place plus one; repeat wraps the rest.
        let left = (spectrogram.newest % len as u64) as f32 / len as f32;
        let uv = Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + 1.0, 1.0));
        painter.image(ring.texture.id(), plot, uv, Color32::WHITE);
        ui.ctx().data_mut(|data| data.insert_temp(id, ring));
    }
    let octave = 12.0 * plot.height() / (high - low);
    for pitch in low.ceil() as i32..=high.floor() as i32 {
        let row = Rect::from_x_y_ranges(
            rect.left()..=plot.left(),
            y(pitch as f32 + 0.5)..=y(pitch as f32 - 0.5),
        );
        let black = matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
        painter.rect_filled(row, 0.0, Color32::from_gray(if black { 42 } else { 188 }));
        if pitch.rem_euclid(12) == 0 && octave >= 10.0 {
            painter.text(
                row.right_center() - egui::vec2(2.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                format!("C{}", pitch.div_euclid(12) - 1),
                egui::FontId::monospace(9.0),
                Color32::from_gray(25),
            );
        }
    }
    for &pitch in pitches {
        let pitch = f32::from(pitch);
        if (low..=high).contains(&pitch) {
            painter.hline(plot.x_range(), y(pitch), Stroke::new(1.0, GUIDE));
        }
    }
}

/// The MIDI note number of `hz`, fractional.
fn note(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

fn hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// A pane's texture: one pixel per column and row, top row highest. Column `i` of a
/// frame (0 the oldest) is at x = (newest + i) mod columns, so a new column overwrites
/// the oldest in place and only new columns are uploaded.
#[derive(Clone)]
struct Ring {
    texture: TextureHandle,
    /// Columns, rows, bins per column and sample rate the texture was drawn for.
    shape: [usize; 4],
    newest: u64,
}

const OPTIONS: TextureOptions = TextureOptions::LINEAR_REPEAT;

/// The pane's texture with every column of `spectrogram` drawn: only the new ones while
/// the shape stays, else all of them.
fn update(
    ctx: &egui::Context,
    ring: Option<Ring>,
    spectrogram: &Spectrogram,
    rows: usize,
    low: f32,
    high: f32,
) -> Ring {
    let columns = spectrogram.columns;
    let len = columns.len().max(1);
    let length = columns.iter().flatten().map(|bins| bins.len()).max();
    let shape = [
        len,
        rows,
        length.unwrap_or(0),
        spectrogram.sample_rate as usize,
    ];
    let bins = length
        .filter(|length| *length >= 2)
        .map(|length| row_bins(spectrogram.sample_rate, length, rows, low, high));
    let column = |x: usize| {
        let mut image = ColorImage::filled([1, rows], BACKGROUND);
        if let (Some(bins), Some(Some(column))) = (&bins, columns.get(x)) {
            if column.len() == shape[2] {
                for (row, range) in bins.iter().enumerate() {
                    let db = column[range.clone()]
                        .iter()
                        .flat_map(|bin| *bin)
                        .fold(FLOOR_DB, f32::max);
                    image.pixels_mut()[row] = color(db);
                }
            }
        }
        image
    };
    let place = |i: usize| ((spectrogram.newest + i as u64) % len as u64) as usize;
    let new = ring
        .as_ref()
        .filter(|ring| ring.shape == shape && ring.newest <= spectrogram.newest)
        .map(|ring| spectrogram.newest - ring.newest)
        .filter(|new| *new < len as u64);
    match (ring, new) {
        (Some(mut ring), Some(new)) => {
            for i in len - new as usize..len {
                ring.texture.set_partial([place(i), 0], column(i), OPTIONS);
            }
            ring.newest = spectrogram.newest;
            ring
        }
        (ring, _) => {
            let mut image = ColorImage::filled([len, rows], BACKGROUND);
            for i in 0..columns.len() {
                let x = place(i);
                for (row, pixel) in column(i).pixels().iter().copied().enumerate() {
                    image.pixels_mut()[row * len + x] = pixel;
                }
            }
            let texture = match ring {
                Some(mut ring) => {
                    ring.texture.set(image, OPTIONS);
                    ring.texture
                }
                None => ctx.load_texture("spectrogram", image, OPTIONS),
            };
            Ring {
                texture,
                shape,
                newest: spectrogram.newest,
            }
        }
    }
}

/// For each row, top first, the bins within its notes. Each row shows the loudest bin
/// and channel among them, so narrow high partials stay visible.
fn row_bins(
    sample_rate: u32,
    length: usize,
    rows: usize,
    low: f32,
    high: f32,
) -> Vec<RangeInclusive<usize>> {
    let bin_hz = sample_rate as f32 / ((length - 1) * 2) as f32;
    let step = (high - low) / rows as f32;
    (0..rows)
        .map(|row| {
            let top = high - row as f32 * step;
            let first = (hz(top - step) / bin_hz).round() as usize;
            let last = (hz(top) / bin_hz).round() as usize;
            first.min(length - 1)..=last.clamp(first, length - 1)
        })
        .collect()
}

fn color(db: f32) -> Color32 {
    let level = ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
    let upper = PALETTE
        .iter()
        .position(|(at, _)| *at >= level)
        .unwrap_or(PALETTE.len() - 1)
        .max(1);
    let ((from, low), (to, high)) = (PALETTE[upper - 1], PALETTE[upper]);
    low.lerp_to_gamma(high, (level - from) / (to - from))
}
