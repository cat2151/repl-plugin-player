//! The whole song in a strip below the top zoom bar, as cat-smf-editor's timeline minimap:
//! every track's notes over one another, faint, and a frame around what the view shows.
//! A drag moves the view along the song; a click centers the view there and is told to the
//! app.
use super::{axis, lane, quads, transport, view::View};
use eframe::egui::{self, Color32, Rect};
use repl_extension_api::tracks::{Click, Tracks};

/// The frame around the shown span.
pub const COLOR: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const BACKGROUND: Color32 = Color32::from_gray(28);
const INSET: f32 = 8.0;
const HEIGHT_SHARE: f32 = 0.18;
const MIN_HEIGHT: f32 = 24.0;
const MAX_HEIGHT: f32 = 56.0;
/// Space between the minimap and the tracks below it.
const AFTER: f32 = 4.0;
const NOTE_TINT: f32 = 0.65;
const SHOWN_TINT: f32 = 0.12;

/// The minimap's rect at the top of `area`, and the rest of `area` below it.
pub fn area(area: Rect) -> (Rect, Rect) {
    let height = (area.height() * HEIGHT_SHARE).clamp(MIN_HEIGHT, MAX_HEIGHT);
    let right = (area.right() - 16.0 - INSET).max(area.left() + INSET + 1.0);
    let bottom = (area.top() + height).min(area.bottom());
    let rect = Rect::from_min_max(area.min + egui::vec2(INSET, 2.0), egui::pos2(right, bottom));
    let below = (rect.bottom() + AFTER).min(area.bottom());
    (rect, area.with_min_y(below))
}

/// How the minimap shows the song and the view: `scale` px a beat in the view, which is
/// `shown` px wide and scrolls at most `furthest` px.
pub struct Span {
    pub scale: f32,
    pub shown: f32,
    pub furthest: f32,
}

/// Draws the minimap in `rect` and moves `view` by a drag or click on it.
pub fn show(ui: &egui::Ui, rect: Rect, project: Option<&Tracks>, view: &mut View, span: Span) {
    if !rect.is_positive() {
        view.grab = None;
        return;
    }
    let end = project.map_or(0.0, |p| p.end).max(0.0);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    painter.rect_filled(rect, 2.0, BACKGROUND);
    let x = |beat: f64| match end > 0.0 {
        true => rect.left() + (beat / end).clamp(0.0, 1.0) as f32 * rect.width(),
        false => rect.left(),
    };
    if let Some(project) = project {
        notes(&painter, rect, project, x);
    }
    let left = f64::from(view.offset().x / span.scale);
    let right = f64::from((view.offset().x + span.shown) / span.scale);
    let shown = match end > 0.0 {
        true => Rect::from_x_y_ranges(x(left)..=x(right), rect.y_range()),
        false => rect,
    };
    painter.rect_filled(shown, 0.0, COLOR.gamma_multiply(SHOWN_TINT));
    let stroke = egui::Stroke::new(1.0, COLOR);
    painter.rect_stroke(shown, 0.0, stroke, egui::StrokeKind::Inside);
    if let Some(project) = project {
        transport::playhead(&painter, x(project.playhead), rect);
    }

    let id = ui.scope_id().with("track-overview-minimap");
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let beat = |p: egui::Pos2| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * end as f32;
    let scroll = |to: f32| to.clamp(0.0, span.furthest.max(0.0));
    if response.drag_started_by(egui::PointerButton::Primary) {
        let origin = ui.input(|input| input.pointer.press_origin());
        // Grabbed inside the frame, the view keeps that place under the pointer.
        view.grab = origin.map(|p| match shown.contains(p) {
            true => beat(p) * span.scale - view.offset().x,
            false => span.shown / 2.0,
        });
    }
    if let Some((grab, at)) = view.grab.zip(response.interact_pointer_pos()) {
        view.scroll_to(0, scroll(beat(at) * span.scale - grab));
        view.follow = false;
    } else if let Some(at) = response
        .interact_pointer_pos()
        .filter(|_| response.clicked())
    {
        view.scroll_to(0, scroll(beat(at) * span.scale - span.shown / 2.0));
        view.follow = false;
        if let Some(project) = project {
            let beat = f64::from(beat(at));
            transport::click(project, Click::Minimap { beat });
        }
    }
    if !ui.input(|input| input.pointer.primary_down()) {
        view.grab = None;
    }
}

/// Every track's notes in its color, faint, over the pitches of all of them.
fn notes(painter: &egui::Painter, rect: Rect, project: &Tracks, x: impl Fn(f64) -> f32) {
    let all = project.tracks.iter().flat_map(|t| &t.clips);
    let Some(span) = axis::pitch_span(all.flat_map(|c| &c.notes).map(|n| n.pitch)) else {
        return;
    };
    let mut mesh = egui::Mesh::default();
    for track in project.tracks {
        let fill = lane::color(track).gamma_multiply(NOTE_TINT);
        for note in track.clips.iter().flat_map(|c| &c.notes) {
            let (top, bottom) = axis::pitch_rows(span, note.pitch, rect.top(), rect.height());
            let note = Rect::from_x_y_ranges(x(note.start)..=x(note.end), top..=bottom);
            quads::add(&mut mesh, note, fill);
        }
    }
    painter.add(mesh);
}
