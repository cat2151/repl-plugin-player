//! Notes flow from right to left; the vertical center line is now.
use eframe::egui::{self, Color32, Rect, Stroke};
use repl_extension_api::{
    clips::{note_span, Note, NoteFlow},
    Frame,
};

/// Beats shown on each side of now.
const SPAN: f64 = 4.0;
const BACKGROUND: Color32 = Color32::from_rgb(14, 16, 24);
const BEAT: Color32 = Color32::from_rgb(34, 38, 52);
const NOW: Color32 = Color32::from_rgb(255, 214, 120);
/// The key the colors follow; the app has no key of its own yet.
const TONIC: u8 = 0;
const MINOR: bool = false;

/// One hue turn over the fifth circle, tonic cyan and tritone (its complement) pink, as in
/// cat-smf-editor. The six Monokai accents keep their exact values; the rest are
/// OKLCH-interpolated between them.
const FIFTH_COLORS: [Color32; 12] = [
    Color32::from_rgb(0x66, 0xd9, 0xef),
    Color32::from_rgb(0x6c, 0xc3, 0xfe),
    Color32::from_rgb(0x8b, 0xa7, 0xfd),
    Color32::from_rgb(0xae, 0x81, 0xff),
    Color32::from_rgb(0xcf, 0x66, 0xe2),
    Color32::from_rgb(0xe9, 0x49, 0xb2),
    Color32::from_rgb(0xf9, 0x26, 0x72),
    Color32::from_rgb(0xfd, 0x97, 0x1f),
    Color32::from_rgb(0xe6, 0xdb, 0x74),
    Color32::from_rgb(0xa6, 0xe2, 0x2e),
    Color32::from_rgb(0x54, 0xea, 0x98),
    Color32::from_rgb(0x2e, 0xe5, 0xd2),
];

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let mut view = None;
    if let Some(clips) = &frame.clips {
        let mut selected = clips.selected.get();
        let none = if frame.language == "ja" {
            "トラックを選択"
        } else {
            "Select track"
        };
        let label = selected.map_or(none, |index| clips.tracks[index].label.as_str());
        egui::ComboBox::from_id_salt("note-flow-track")
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, "—");
                for (index, track) in clips.tracks.iter().enumerate() {
                    ui.selectable_value(&mut selected, Some(index), &track.label);
                }
            });
        if selected == clips.selected.replace(selected) && selected.is_some() {
            view = Some(clips.note_flow());
        }
    }
    let size = egui::vec2(ui.available_width(), ui.available_height().max(160.0));
    plot(ui, view.as_ref(), size);
}

pub(crate) fn plot(
    ui: &mut egui::Ui,
    view: Option<&NoteFlow<impl AsRef<[Note]>>>,
    size: egui::Vec2,
) {
    if view.is_some_and(|view| view.playing) {
        ui.ctx().request_repaint();
    }
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BACKGROUND);
    let now = view.map_or(0.0, |clips| clips.playhead);
    let x = |beat: f64| rect.center().x + ((beat - now) / SPAN) as f32 * rect.width() / 2.0;
    let mut beat = (now - SPAN).ceil();
    while beat <= now + SPAN {
        painter.vline(x(beat), rect.y_range(), Stroke::new(1.0, BEAT));
        beat += 1.0;
    }
    if let Some(clips) = view {
        let notes = clips.notes.as_ref();
        if let Some((low, high)) = pitch_range(notes) {
            let row = rect.height() / f32::from(high - low + 1);
            for (note, start, end) in visible(notes, clips.repeat, now) {
                let top = rect.top() + f32::from(high - note.pitch) * row;
                let shape = Rect::from_x_y_ranges(x(start)..=x(end), top..=top + row)
                    .shrink2(egui::vec2(1.0, row.min(8.0) * 0.12));
                let color = fifth_color(note.pitch, TONIC, MINOR);
                if start <= now && now < end {
                    let glow = color.gamma_multiply(0.25);
                    painter.rect_filled(shape.expand(row * 0.35), row * 0.5, glow);
                    painter.rect_filled(shape, 2.0, color.lerp_to_gamma(Color32::WHITE, 0.35));
                } else {
                    let past = end <= now;
                    painter.rect_filled(
                        shape,
                        2.0,
                        color.gamma_multiply(if past { 0.35 } else { 0.9 }),
                    );
                }
            }
        }
    }
    painter.vline(rect.center().x, rect.y_range(), Stroke::new(2.0, NOW));
}

/// The pitch's color by its fifths from the tonic; minor turns the sharp side toward purple,
/// major toward green.
fn fifth_color(pitch: u8, tonic: u8, minor: bool) -> Color32 {
    let up = (7 * (i16::from(pitch % 12) - i16::from(tonic % 12))).rem_euclid(12) as usize;
    FIFTH_COLORS[if minor { up } else { (12 - up) % 12 }]
}

/// Each drawing of a note within `SPAN` of `now`, as (note, start, end). A loop repeats the
/// notes inside it; notes outside the loop are not played and not drawn.
fn visible(notes: &[Note], repeat: Option<(f64, f64)>, now: f64) -> Vec<(&Note, f64, f64)> {
    let (from, to) = (now - SPAN, now + SPAN);
    let mut drawn = Vec::new();
    let repeat = repeat.filter(|(start, end)| end > start);
    for note in notes {
        let Some((on, off)) = note_span(note.start, note.end, repeat) else {
            continue;
        };
        match repeat {
            Some((start, end)) => {
                let length = end - start;
                let first = ((from - off) / length).floor() as i64;
                let last = ((to - on) / length).ceil() as i64;
                for turn in first..=last {
                    let shift = turn as f64 * length;
                    if on + shift < to && off + shift > from {
                        drawn.push((note, on + shift, off + shift));
                    }
                }
            }
            None if on < to && off > from => drawn.push((note, on, off)),
            None => {}
        }
    }
    drawn
}

/// The track's pitches with a margin, at least an octave, so rows stay put while notes flow.
fn pitch_range(notes: &[Note]) -> Option<(u8, u8)> {
    let low = notes.iter().map(|note| note.pitch).min()?;
    let high = notes.iter().map(|note| note.pitch).max()?;
    let low = low.saturating_sub(2);
    let high = high.saturating_add(2).max(low.saturating_add(11)).min(127);
    Some((low.min(high.saturating_sub(11)), high))
}
