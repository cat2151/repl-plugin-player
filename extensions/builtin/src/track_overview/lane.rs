//! One track's row as cat-smf-editor's Track Overview draws it: the name with a color strip
//! on the left, and the lane with measure lines, notes and a frame per clip.
use super::{axis, quads};
use eframe::egui::{self, emath::GuiRounding, Color32, Painter, Rect};
use repl_extension_api::tracks::{Clip, Track};

pub const NAMES_WIDTH: f32 = 120.0;
/// Height of one track's row, the gap included.
pub const ROW_HEIGHT: f32 = 60.0;
const EMPTY_FILL: Color32 = Color32::from_gray(40);
/// The color of a track of audio clips only, which has no place in the Song's colors.
const AUDIO_ONLY: Color32 = Color32::from_gray(160);
/// Space between two tracks' rows.
const GAP: f32 = 4.0;
/// Width of the track color strip at the name's left.
const STRIP: f32 = 4.0;
const LANE_TINT: f32 = 0.12;
const MEASURE_TINT: f32 = 0.3;
const FRAME_TINT: f32 = 0.7;
const CLIP_TINT: f32 = 0.8;
/// A muted clip and a track out of the mix.
const SILENT_TINT: f32 = 0.25;
/// The ground of an audio clip.
const AUDIO_TINT: f32 = 0.25;
/// Width of the dense mark at a drum's Note On.
const ONSET_WIDTH: f32 = 2.0;
const TAIL_TINT: f32 = 0.25;
/// Room above the notes for the clip names, in a track with named clips.
const LABEL_ROOM: f32 = 16.0;
/// MIDI channel 10, read as percussion by convention.
const PERCUSSION_CHANNEL: u8 = 9;

pub fn color(track: &Track) -> Color32 {
    track.place.map_or(AUDIO_ONLY, crate::pattern_card::color)
}

/// The row less the gap that separates it from its neighbors.
fn lane(rect: Rect) -> Rect {
    rect.shrink2(egui::vec2(0.0, GAP / 2.0))
}

/// The track's name and plugins over its color, cut at the row's edges.
pub fn name(painter: &Painter, rect: Rect, track: &Track) {
    let color = color(track);
    let lane = lane(rect);
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(lane));
    painter.rect_filled(lane, 0.0, color.gamma_multiply(LANE_TINT));
    painter.rect_filled(lane.with_max_x(lane.left() + STRIP), 0.0, color);
    let font = egui::FontId::proportional(12.0);
    let at = egui::pos2(lane.left() + STRIP + 4.0, lane.top() + 2.0);
    let label = painter.text(
        at,
        egui::Align2::LEFT_TOP,
        &track.label,
        font.clone(),
        color,
    );
    if !track.plugins.is_empty() {
        let at = egui::pos2(at.x, label.bottom() + 2.0);
        painter.text(at, egui::Align2::LEFT_TOP, &track.plugins, font, color);
    }
}

/// Whether every note of the track's unmuted MIDI clips is on channel 10.
fn drums(track: &Track) -> bool {
    let clips = track.clips.iter().filter(|c| !c.muted && c.audio.is_none());
    let mut channels = clips.flat_map(|c| &c.notes).map(|n| n.channel);
    channels.next() == Some(PERCUSSION_CHANNEL) && channels.all(|c| c == PERCUSSION_CHANNEL)
}

/// What a clip is called on its frame: its pattern's name, or an audio clip's file name.
fn clip_label(clip: &Clip) -> String {
    match &clip.audio {
        Some(audio) if clip.name.is_empty() => audio
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        _ => clip.name.clone(),
    }
}

/// The track's lane in `rect`, whose left is the timeline's start, at `scale` px a beat:
/// only what `painter` shows.
pub fn draw(painter: &Painter, rect: Rect, track: &Track, measures: &[f64], scale: f32) {
    let lane = lane(rect);
    // The lane spans the whole song; shapes that long lose precision and flicker while scrolling.
    let shown = (lane.intersect(painter.clip_rect())).round_to_pixels(painter.pixels_per_point());
    if !shown.is_positive() {
        return;
    }
    if track.clips.is_empty() {
        painter.rect_filled(shown, 0.0, EMPTY_FILL);
        return;
    }
    let color = color(track);
    let x = |beat: f64| rect.left() + axis::x(beat, scale);
    painter.rect_filled(shown, 0.0, color.gamma_multiply(LANE_TINT));
    let measure = egui::Stroke::new(1.0, color.gamma_multiply(MEASURE_TINT));
    for &beat in measures {
        if shown.x_range().contains(x(beat)) {
            painter.vline(x(beat), shown.y_range(), measure);
        }
    }
    let labels = track.clips.iter().any(|c| !clip_label(c).is_empty());
    // A row zoomed shorter than the room keeps half of itself for the notes.
    let notes = match labels {
        true => rect.with_min_y(rect.top() + LABEL_ROOM.min(rect.height() / 2.0)),
        false => rect,
    };
    let drums = drums(track);
    let span = axis::pitch_span(track.clips.iter().flat_map(|c| &c.notes).map(|n| n.pitch));
    for clip in &track.clips {
        let tint = match clip.muted || !track.admitted_to_mix {
            true => SILENT_TINT,
            false => 1.0,
        };
        let block = Rect::from_x_y_ranges(x(clip.start)..=x(clip.end), lane.y_range());
        if !block.intersects(shown) {
            continue;
        }
        if clip.audio.is_some() {
            let ground = block.intersect(shown);
            painter.rect_filled(ground, 0.0, color.gamma_multiply(AUDIO_TINT * tint));
        }
        if let Some(span) = span {
            let fill = color.gamma_multiply(tint);
            let mut mesh = egui::Mesh::default();
            for n in &clip.notes {
                let (top, bottom) = axis::pitch_rows(span, n.pitch, notes.top(), notes.height());
                let note = Rect::from_x_y_ranges(x(n.start)..=x(n.end), top..=bottom);
                draw_note(&mut mesh, shown, note, drums, fill);
            }
            painter.add(mesh);
        }
        let frame = color.gamma_multiply(CLIP_TINT.min(tint));
        painter.rect_stroke(
            block,
            1.0,
            egui::Stroke::new(1.0, frame),
            egui::StrokeKind::Inside,
        );
        let name = clip_label(clip);
        if !name.is_empty() {
            let cut = block.intersect(shown);
            painter.with_clip_rect(cut).text(
                egui::pos2(block.left().max(cut.left()) + 3.0, block.top() + 1.0),
                egui::Align2::LEFT_TOP,
                name,
                egui::FontId::proportional(11.0),
                frame,
            );
        }
    }
    let frame = egui::Stroke::new(1.0, color.gamma_multiply(FRAME_TINT));
    painter.hline(shown.x_range(), shown.top() + 0.5, frame);
    painter.hline(shown.x_range(), shown.bottom() - 0.5, frame);
    for x in [lane.left() + 0.5, lane.right() - 0.5] {
        if shown.x_range().contains(x) {
            painter.vline(x, shown.y_range(), frame);
        }
    }
}

/// `note` in the parts `shown` holds; a drum's only its Note On densely.
fn draw_note(mesh: &mut egui::Mesh, shown: Rect, note: Rect, drums: bool, fill: Color32) {
    if !note.intersects(shown) {
        return;
    }
    let split = match drums {
        true => note.right().min(note.left() + ONSET_WIDTH),
        false => note.right(),
    };
    for (part, fill) in [
        (note.with_max_x(split), fill),
        (note.with_min_x(split), fill.gamma_multiply(TAIL_TINT)),
    ] {
        let part = part.intersect(shown);
        if part.is_positive() {
            quads::add(mesh, part, fill);
        }
    }
}
