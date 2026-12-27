//! Every track of the project in one pane, as cat-smf-editor's Track Overview shows them: a
//! row per track with its name on the left and its clips' notes on a lane in its color,
//! zoom bars on the top and left edges, the whole song in a minimap below the top one, and
//! the loop in a row above the tracks. While playing, the view keeps the playhead in its
//! middle. The pane reads only [`Frame::tracks`] and tells the app where it was clicked.
mod axis;
mod bars;
mod lane;
mod minimap;
mod quads;
mod transport;
mod view;

use eframe::egui;
use repl_extension_api::{
    tracks::{Click, Tracks},
    Frame,
};
use view::View;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    // Per pane instance: the app draws each instance under its own id.
    let id = ui.scope_id().with("track-overview-view");
    let mut view: View = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let project = frame.tracks.as_ref();
    let tracks = project.map_or(&[][..], |p| p.tracks);
    let end = project.map_or(0.0, |p| p.end);
    let playing = project.is_some_and(|p| p.playing);
    let playhead = project.map_or(0.0, |p| p.playhead);
    view.transport(playing);
    let measures = axis::measures(project.map_or(&[][..], |p| p.signatures), end);
    let area = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
    let (zones, inner) = bars::zones(area);
    let (map, content) = minimap::area(inner);
    let (repeat, content) = transport::repeat_area(content);
    let names = content.with_max_x(content.left() + lane::NAMES_WIDTH.min(content.width()));
    let body = content.with_min_x(names.right());
    // Scroll bars beside the rows rather than over them, as cat-smf-editor's.
    let mut scroll = ui.spacing().scroll;
    scroll.floating = false;
    let shown = body.size() - egui::Vec2::splat(scroll.allocated_width());
    let viewport = egui::Rect::from_min_size(body.min, shown.max(egui::Vec2::ZERO));
    let unzoomed = egui::vec2(
        axis::width(end, axis::PX_PER_BEAT),
        lane::ROW_HEIGHT * tracks.len() as f32,
    );
    let least = view::least(viewport.size(), unzoomed);
    bars::show(ui, zones, viewport, &mut view, least);
    let scale = axis::PX_PER_BEAT * view.zoom.x;
    let row = lane::ROW_HEIGHT * view.zoom.y;
    let width = axis::width(end, scale).max(viewport.width());
    let furthest = width - viewport.width();
    let at = axis::x(playhead, scale);
    view.follow(playing, at, viewport.width(), furthest);
    let span = minimap::Span {
        scale,
        shown: viewport.width(),
        furthest,
    };
    minimap::show(ui, map, project, &mut view, span);
    // Where time scrolls to unless a hand moves it in the scroll area.
    let asked = view.offset().x.clamp(0.0, furthest.max(0.0));
    let rows = ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        ui.spacing_mut().scroll = scroll;
        let mut area = egui::ScrollArea::both()
            .id_salt("track-overview")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            );
        if let Some(offset) = view.pending.take() {
            area = area.scroll_offset(offset);
        }
        area.show_viewport(ui, |ui, visible| {
            let height = row * tracks.len() as f32;
            let (whole, response) =
                ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
            let screen = visible.translate(whole.min.to_vec2());
            for (index, track) in tracks.iter().enumerate() {
                let top = whole.top() + index as f32 * row;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(whole.left(), top),
                    egui::vec2(width, row),
                );
                let clip = rect.intersect(screen);
                if clip.height() <= 0.0 {
                    continue;
                }
                lane::draw(&ui.painter_at(clip), rect, track, &measures, scale);
                // Outside the scroll area, whose clip would hide the names.
                let header = egui::Rect::from_x_y_ranges(names.x_range(), rect.y_range());
                let shown = egui::Rect::from_x_y_ranges(names.x_range(), clip.y_range());
                let painter = egui::Painter::new(ui.ctx().clone(), ui.layer_id(), shown);
                lane::name(&painter, header, track);
            }
            let lanes = whole.intersect(screen);
            transport::playhead(&ui.painter_at(lanes), whole.left() + at, lanes);
            let clicked = (response.interact_pointer_pos()).filter(|_| response.clicked());
            if let Some((project, at)) = project.zip(clicked) {
                let (x, y) = (at.x - whole.left(), at.y - whole.top());
                if let Some(click) = measure(project, &measures, x / scale, y / row) {
                    transport::click(project, click);
                    view.follow = true;
                }
            }
        })
    });
    view.scroll = rows.inner.state.clamped_offset();
    if (view.scroll.x - asked).abs() > 1.0 {
        view.follow = false;
    }
    let origin = viewport.left() - view.scroll.x;
    let repeat = repeat.intersect(egui::Rect::from_x_y_ranges(
        viewport.x_range(),
        repeat.y_range(),
    ));
    let loop_span = project.and_then(|p| p.repeat);
    transport::repeat(ui.painter(), repeat, origin, scale, loop_span);
    ui.data_mut(|data| data.insert_temp(id, view));
}

/// The measure clicked `beat` beats into the song and `row` rows down, or `None` past the
/// song's end and below the last track.
fn measure(project: &Tracks, measures: &[f64], beat: f32, row: f32) -> Option<Click> {
    let track = (row >= 0.0).then_some(row.floor() as usize)?;
    project.tracks.get(track)?;
    let beat = axis::measure_at(measures, f64::from(beat), project.end)?;
    Some(Click::Measure { track, beat })
}
