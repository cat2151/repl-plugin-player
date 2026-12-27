//! What one pane keeps between frames: its zoom on each axis, where it is scrolled and
//! whether it follows the playhead, and how a zoom moves the scroll. Axis 0 is time, axis 1
//! the tracks.
use eframe::egui::{self, Vec2};

/// Zoom factor of a click on a zoom bar; a right click divides by it.
pub const CLICK: f32 = 3.0 / 2.0;
/// Share of the view that a span dragged on a zoom bar fills.
pub const FIT: f32 = 0.9;
const WHEEL: f32 = 0.01;
const MAX: f32 = 64.0;
/// A floor for the zoom that shows everything, so a view of no size cannot reach zero.
const MIN: f32 = 1.0e-4;

#[derive(Clone)]
pub struct View {
    /// Times the unzoomed size: 96 px a beat and 60 px a track.
    pub zoom: Vec2,
    /// The scroll last frame, and the one this frame takes.
    pub scroll: Vec2,
    pub pending: Option<Vec2>,
    /// The zoom bar being dragged, and where on its axis the drag started in the view.
    pub bar_drag: Option<(usize, f32)>,
    /// Where in the view the minimap's drag holds the content it grabbed.
    pub grab: Option<f32>,
    /// Whether the view keeps the playhead in its middle while playing. Moving the view
    /// along time by hand stops it; a click on a row or playing again starts it.
    pub follow: bool,
    pub was_playing: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: Vec2::splat(1.0),
            scroll: Vec2::ZERO,
            pending: None,
            bar_drag: None,
            grab: None,
            follow: true,
            was_playing: false,
        }
    }
}

/// Zoom factor of a wheel turn of `delta` points.
pub fn wheel(delta: f32) -> f32 {
    (delta * WHEEL).exp()
}

/// The zoom that fits `content`, unzoomed, into `view` on each axis, and no more than 1.
pub fn least(view: Vec2, content: Vec2) -> Vec2 {
    let fit = |view: f32, content: f32| match content > 0.0 {
        true => (view / content).clamp(MIN, 1.0),
        false => 1.0,
    };
    egui::vec2(fit(view.x, content.x), fit(view.y, content.y))
}

impl View {
    /// The scroll this frame shows, before the scroll area clamps it.
    pub fn offset(&self) -> Vec2 {
        self.pending.unwrap_or(self.scroll)
    }

    /// Scrolls `axis` to `to`, keeping the other axis.
    pub fn scroll_to(&mut self, axis: usize, to: f32) {
        let mut offset = self.offset();
        offset[axis] = to.max(0.0);
        self.pending = Some(offset);
    }

    /// Zooms `axis` by `factor`, no less than `least` and no more than 64, and moves the
    /// content `anchor` px into the view to `target` px into it.
    pub fn zoom(&mut self, axis: usize, factor: f32, (anchor, target): (f32, f32), least: f32) {
        let from = self.zoom[axis];
        let to = (from * factor).clamp(least.clamp(MIN, 1.0), MAX);
        let scroll = self.offset()[axis];
        self.zoom[axis] = to;
        self.scroll_to(axis, (scroll + anchor) * to / from - target);
        if axis == 0 {
            self.follow = false;
        }
    }

    /// Follows the playhead again when playback starts.
    pub fn transport(&mut self, playing: bool) {
        if playing && !self.was_playing {
            self.follow = true;
        }
        self.was_playing = playing;
    }

    /// While following and `playing`, scrolls time so `x` is in the middle of a view `shown`
    /// px wide that scrolls at most `furthest` px.
    pub fn follow(&mut self, playing: bool, x: f32, shown: f32, furthest: f32) {
        if playing && self.follow {
            self.scroll_to(0, (x - shown / 2.0).clamp(0.0, furthest.max(0.0)));
        }
    }
}
