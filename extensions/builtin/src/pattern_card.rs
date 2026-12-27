//! A pattern drawn as cat-smf-editor draws one: its track's color as the ground, its notes in
//! that color with the lowest and highest at the bottom and top, and its name on a tag.
//! The Pattern list draws a card with [`paint`], and a Scene's with [`paint_scene`]; the Song
//! frames a placement with the parts.
use eframe::egui::{self, Color32, Painter, Rect};
use repl_extension_api::{clips::Track, pattern_song::PatternEntry};

/// One measure of a pattern, in the Pattern list and in the Song.
pub const MEASURE: egui::Vec2 = egui::vec2(64.0, 30.0);
const FILL_OPACITY: f32 = 0.18;
const NOTE_HEIGHT: f32 = 3.0;
/// Width of the dense mark at a Note On.
const ONSET_WIDTH: f32 = 2.0;
/// Opacity of a note past its Note On, so repeated notes read apart from a held one.
const HELD_OPACITY: f32 = 0.45;

/// The color of the track `track_id` among `tracks`, by [`color`].
pub fn track_color(tracks: &[Track], track_id: &str) -> Option<Color32> {
    let index = tracks.iter().position(|t| t.track_id == track_id)?;
    Some(color(index))
}

/// One Monokai accent per track, by its place among the tracks; cat-smf-editor's colors. Its
/// first track is the conductor, without notes, so the first track here takes the second.
pub fn color(place: usize) -> Color32 {
    const COLORS: [Color32; 6] = [
        Color32::from_rgb(0x66, 0xd9, 0xef),
        Color32::from_rgb(0xf9, 0x26, 0x72),
        Color32::from_rgb(0xfd, 0x97, 0x1f),
        Color32::from_rgb(0xa6, 0xe2, 0x2e),
        Color32::from_rgb(0xae, 0x81, 0xff),
        Color32::from_rgb(0xe6, 0xdb, 0x74),
    ];
    COLORS[(place + 1) % COLORS.len()]
}

/// Measures `first..end` of `pattern` in `rect`: ground, frame and notes, and the name when
/// the pattern starts there.
pub fn paint(
    ui: &egui::Ui,
    rect: Rect,
    tracks: &[Track],
    pattern: &PatternEntry,
    (first, end): (u32, u32),
    selected: bool,
) {
    let painter = ui.painter_at(rect);
    let fill = ground(ui, tracks, pattern);
    painter.rect(
        rect,
        3.0,
        fill,
        frame(ui, selected),
        egui::StrokeKind::Inside,
    );
    measure_notes(ui, &painter, rect, tracks, pattern, (first, end));
    if first == 0 {
        name_tag(ui, &painter, rect, &pattern.name);
    }
}

/// A Scene in `rect`, framed as a pattern is: its name on the ground of no track.
pub fn paint_scene(ui: &egui::Ui, rect: Rect, name: &str, selected: bool) {
    let painter = ui.painter_at(rect);
    let fill = ui.visuals().faint_bg_color;
    painter.rect(
        rect,
        3.0,
        fill,
        frame(ui, selected),
        egui::StrokeKind::Inside,
    );
    name_tag(ui, &painter, rect, name);
}

fn frame(ui: &egui::Ui, selected: bool) -> egui::Stroke {
    let v = ui.visuals();
    if selected {
        egui::Stroke::new(2.0, v.selection.stroke.color)
    } else {
        egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color)
    }
}

/// The ground under `pattern`: its track's color, fainter than its notes.
pub fn ground(ui: &egui::Ui, tracks: &[Track], pattern: &PatternEntry) -> Color32 {
    let color = track_color(tracks, &pattern.track_id);
    color.map_or(ui.visuals().faint_bg_color, |c| {
        c.gamma_multiply(FILL_OPACITY)
    })
}

/// The notes of measures `first..end` of `pattern` across `rect`, with `painter`.
pub fn measure_notes(
    ui: &egui::Ui,
    painter: &Painter,
    rect: Rect,
    tracks: &[Track],
    pattern: &PatternEntry,
    (first, end): (u32, u32),
) {
    // No side inset: an inset would read as a rest at every bar line.
    let area = rect.shrink2(egui::vec2(0.0, rect.height() * 0.05));
    let color = track_color(tracks, &pattern.track_id).unwrap_or(ui.visuals().text_color());
    notes(painter, area, pattern, (first as f32, end as f32), color);
}

fn notes(
    painter: &Painter,
    area: Rect,
    pattern: &PatternEntry,
    (from, to): (f32, f32),
    c: Color32,
) {
    let pitches = || pattern.notes.iter().map(|n| n.pitch);
    let (Some(low), Some(high)) = (pitches().min(), pitches().max()) else {
        return;
    };
    let travel = area.height() - NOTE_HEIGHT;
    let x = |at: f32| area.left() + (at - from) / (to - from) * area.width();
    for n in pattern
        .notes
        .iter()
        .filter(|n| n.start < to && n.end > from)
    {
        let height = if high == low {
            0.5
        } else {
            f32::from(n.pitch - low) / f32::from(high - low)
        };
        let top = area.bottom() - NOTE_HEIGHT - height * travel;
        let (left, right) = (x(n.start.max(from)), x(n.end.min(to)));
        let size = |width: f32| egui::vec2(width.max(ONSET_WIDTH), NOTE_HEIGHT);
        let min = egui::pos2(left, top);
        let held = Rect::from_min_size(min, size(right - left));
        painter.rect_filled(held, 0.0, c.gamma_multiply(HELD_OPACITY));
        if n.start >= from {
            painter.rect_filled(Rect::from_min_size(min, size(ONSET_WIDTH)), 0.0, c);
        }
    }
}

/// The notes span the pattern's height, so its name needs its own ground.
pub fn name_tag(ui: &egui::Ui, painter: &Painter, rect: Rect, label: &str) {
    let v = ui.visuals();
    let text = v.strong_text_color();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = painter.layout_no_wrap(label.to_owned(), font, text);
    let at = rect.min + egui::vec2(4.0, 2.0);
    painter.rect_filled(
        Rect::from_min_size(at, galley.size()).expand(1.0),
        2.0,
        v.panel_fill.gamma_multiply(0.7),
    );
    painter.galley(at, galley, text);
}
