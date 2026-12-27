//! The breakbeat snippet's buffers, top to bottom on one time scale: the drum phrase, its
//! render with the slice boundaries, the same without the effects, the slices in their colors, the phrase that plays
//! them in a new order, and the result. A click on a WAV row or a slice previews that
//! buffer, and on a MIDI row the WAV rendered from it; the row previewing has a colored frame.
//! The `drum kit` button above the rows, or a right click on the drum phrase, asks the
//! script to browse for its drum kit; the `drum pattern` button asks for the phrase's notes to
//! be shown for editing, and the `to timeline` button for the result to be put in the song. The buttons after them are the effects its render goes through, in
//! order: a click asks to browse for another in its place, a right click to take it out, and
//! `+` for one more at the end. A right click on the render is a click on the last of them.
//! The row without the effects has only a gray frame until a click on it
//! asks the script to make and preview it: a render stops the loop, as the preview does. While the script makes them again, every row has
//! a faint frame, and a row not made again yet is only a gray frame with its name.
mod model;

use eframe::egui::{self, Color32, Rect, Sense, Stroke};
use model::{Kind, Model, Note, Row, Slot, SLOTS};
use repl_extension_api::{buffers::BuffersPane, Frame};
use std::cell::RefCell;

const ROLL_HEIGHT: f32 = 40.0;
const WAVE_HEIGHT: f32 = 56.0;
const SLICE_HEIGHT: f32 = 24.0;

thread_local! {
    /// The rows read at a generation of the buffers.
    static MODEL: RefCell<Option<Model>> = const { RefCell::new(None) };
}

pub(super) fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.buffers else {
        return;
    };
    MODEL.with_borrow_mut(|model| {
        if model
            .as_ref()
            .is_none_or(|m| m.generation != pane.generation)
        {
            *model = Some(model::read(pane.generation, pane.buffers));
        }
        draw(ui, model.as_ref().expect("read above"), pane);
    });
}

/// The color of slice `index`: hues around the wheel.
fn slice_color(index: usize) -> Color32 {
    let hue = (index as f32 * 0.618_034).fract();
    egui::ecolor::Hsva::new(hue, 0.55, 0.85, 1.0).into()
}

/// How a row's frame shows the making.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// No making runs.
    Idle,
    /// Made again by the making that runs.
    Made,
    /// Not made again yet: no contents, only the frame.
    Unmade,
}

/// The frame of an unmade row.
const UNMADE: Color32 = Color32::from_gray(110);

fn frame_stroke(ui: &egui::Ui, look: Look, previewing: bool) -> Stroke {
    let visuals = ui.visuals();
    match look {
        _ if previewing => Stroke::new(2.0, visuals.selection.stroke.color),
        Look::Idle => Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        Look::Made => Stroke::new(1.0, visuals.selection.stroke.color.gamma_multiply(0.45)),
        Look::Unmade => Stroke::new(1.0, UNMADE),
    }
}

fn height(slot: Slot) -> f32 {
    match slot {
        Slot::Drum | Slot::Chop => ROLL_HEIGHT,
        Slot::Render | Slot::Dry | Slot::Result => WAVE_HEIGHT,
        Slot::Slices => SLICE_HEIGHT,
    }
}

fn draw(ui: &mut egui::Ui, model: &Model, pane: &BuffersPane) {
    ui.horizontal_wrapped(|ui| {
        for (text, key) in [
            ("drum kit", model::KIT),
            ("drum pattern", model::PATTERN),
            ("to timeline", model::ARRANGE),
        ] {
            if ui.button(text).clicked() {
                pane.browse.set(Some(key.to_owned()));
            }
        }
        for (index, name) in model.effects.iter().enumerate() {
            let button = ui.button(name);
            if button.clicked() {
                pane.browse.set(Some(model::effect(index)));
            } else if button.secondary_clicked() {
                pane.browse.set(Some(model::effect_off(index)));
            }
        }
        if ui.button("+").clicked() {
            pane.browse.set(Some(model::effect(model.effects.len())));
        }
    });
    let span = model.seconds.max(1e-3);
    let Some(unmade) = pane.making else {
        let find = |slot: Slot| model.rows.iter().find(|row| row.slot == slot);
        for slot in SLOTS {
            match find(slot) {
                Some(row) => draw_row(ui, span, slot, Some(row), Look::Idle, pane),
                None if slot == Slot::Dry && find(Slot::Render).is_some() => {
                    draw_row(ui, span, slot, None, Look::Unmade, pane)
                }
                None => {}
            }
        }
        return;
    };
    // Every row has its place, made or not.
    for slot in SLOTS {
        let row = model.rows.iter().find(|row| row.slot == slot);
        let made = row.is_some_and(|row| !row.sources.iter().any(|s| unmade.contains(s)));
        let look = if made { Look::Made } else { Look::Unmade };
        draw_row(ui, span, slot, row, look, pane);
    }
}

fn draw_row(
    ui: &mut egui::Ui,
    span: f64,
    slot: Slot,
    row: Option<&Row>,
    look: Look,
    pane: &BuffersPane,
) {
    let width = ui.available_width();
    let preview = row.and_then(|row| row.preview);
    let browse = row.and_then(|row| row.browse);
    let makes = slot == Slot::Dry && row.is_none() && pane.making.is_none();
    let sense = if preview.is_some() || browse.is_some() || makes {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height(slot)), sense);
    let x = |seconds: f64| rect.left() + (seconds / span) as f32 * rect.width();
    let painter = ui.painter_at(rect);
    match row
        .filter(|_| look != Look::Unmade)
        .map(|row| (row, &row.kind))
    {
        None => {}
        Some((_, Kind::Roll(notes))) => roll(&painter, rect, notes, &x, ui.visuals().text_color()),
        Some((row, Kind::Wave { peaks, boundaries })) => {
            let right = x(row.seconds);
            let color = ui.visuals().text_color();
            for (column, [low, high]) in peaks.iter().enumerate() {
                let at = rect.left() + (right - rect.left()) * column as f32 / peaks.len() as f32;
                let y = |v: f32| rect.center().y - v.clamp(-1.0, 1.0) * rect.height() / 2.0;
                let points = [egui::pos2(at, y(*high)), egui::pos2(at, y(*low) + 0.5)];
                painter.line_segment(points, Stroke::new(1.0, color));
            }
            for (index, &start) in boundaries.iter().enumerate() {
                let at = x(start);
                let points = [egui::pos2(at, rect.top()), egui::pos2(at, rect.bottom())];
                painter.line_segment(points, Stroke::new(1.0, slice_color(index)));
            }
        }
        Some((_, Kind::Slices(slices))) => {
            for (index, slice) in slices.iter().enumerate() {
                let block = Rect::from_x_y_ranges(
                    x(slice.start) + 1.0..=x(slice.start + slice.seconds) - 1.0,
                    rect.y_range(),
                );
                let id = ui.scope_id().with(("slice", index));
                if ui.interact(block, id, Sense::click()).clicked() {
                    pane.preview.set(Some(slice.name.clone()));
                }
                painter.rect_filled(block, 2.0, slice_color(index));
                if pane.previewing == Some(slice.name.as_str()) {
                    let stroke = frame_stroke(ui, look, true);
                    painter.rect_stroke(block, 2.0, stroke, egui::StrokeKind::Inside);
                }
            }
        }
    }
    label(&painter, rect, slot, ui);
    // The slices have their own frames while no making runs.
    if slot != Slot::Slices || look != Look::Idle {
        let playing = preview.is_some() && pane.previewing == preview;
        let stroke = frame_stroke(ui, look, playing);
        painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
    }
    if response.clicked() {
        pane.preview.set(preview.map(str::to_owned));
        if makes {
            pane.browse.set(Some(model::DRY.to_owned()));
        }
    }
    if response.secondary_clicked() {
        pane.browse.set(browse.map(str::to_owned));
    }
    ui.add_space(4.0);
}

fn label(painter: &egui::Painter, rect: Rect, slot: Slot, ui: &egui::Ui) {
    if let Some(label) = slot.label() {
        let at = rect.left_top() + egui::vec2(4.0, 2.0);
        let font = egui::FontId::proportional(10.0);
        let color = ui.visuals().weak_text_color();
        painter.text(at, egui::Align2::LEFT_TOP, label, font, color);
    }
}

fn roll(
    painter: &egui::Painter,
    rect: Rect,
    notes: &[Note],
    x: &dyn Fn(f64) -> f32,
    color: Color32,
) {
    let (low, high) = notes.iter().fold((u8::MAX, 0), |(low, high), note| {
        (low.min(note.key), high.max(note.key))
    });
    let keys = f32::from(high.saturating_sub(low)) + 1.0;
    let lane = ((rect.height() - 4.0) / keys).clamp(2.0, 8.0);
    for note in notes {
        let top = rect.bottom() - 2.0 - lane * (f32::from(note.key - low) + 1.0);
        let block = Rect::from_x_y_ranges(
            x(note.start)..=x(note.end).max(x(note.start) + 2.0),
            top..=top + lane - 1.0,
        );
        painter.rect_filled(block, 1.0, note.slice.map_or(color, slice_color));
    }
}
