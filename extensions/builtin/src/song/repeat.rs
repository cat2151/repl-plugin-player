//! The measure numbers above the lanes as the A-B repeat's band, as cat-smf-editor's band
//! above its Song: a left drag sets the measures repeated, a right click or drag moves the
//! nearer end of the range, and a left click clears it. The range is drawn as the ground of
//! its measures' numbers, with a line at each end.
use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, Sense, Shape, Stroke};
use repl_extension_api::pattern_song::Action;

/// cat-smf-editor's color of a repeated range.
const RANGE: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);

/// The measure numbers laid out from the left; [`Band::finish`] makes them one band.
pub struct Band {
    headers: Vec<Rect>,
    /// Where the range goes, below the numbers drawn after it.
    ground: egui::layers::ShapeIdx,
}

impl Band {
    pub fn begin(ui: &egui::Ui) -> Self {
        Self {
            headers: Vec::new(),
            ground: ui.painter().add(Shape::Noop),
        }
    }

    /// The number of `measure` over its column, `width` wide.
    pub fn header(&mut self, ui: &mut egui::Ui, measure: u32, width: f32) {
        let size = egui::vec2(width, ui.spacing().interact_size.y);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        (ui.painter()).text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            measure.to_string(),
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        );
        self.headers.push(rect);
    }

    /// Draws `repeat`, or the range a drag on the band is making, and what the pointer asks.
    pub fn finish(self, ui: &egui::Ui, repeat: Option<(u32, u32)>) -> Option<Action> {
        let (first, last) = (*self.headers.first()?, *self.headers.last()?);
        let id = ui.make_persistent_id("song-repeat");
        let response = ui.interact(first.union(last), id, Sense::click_and_drag());
        let pointer = response
            .interact_pointer_pos()
            .or(ui.ctx().pointer_latest_pos());
        let at = |pos: Pos2| self.measure(pos.x);
        if response.drag_started_by(PointerButton::Primary) {
            if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                ui.data_mut(|data| data.insert_temp(id, at(origin)));
            }
        }
        let mut shown = repeat;
        let mut action = None;
        let left = (response.dragged_by(PointerButton::Primary))
            .then_some(false)
            .or(response
                .drag_stopped_by(PointerButton::Primary)
                .then_some(true));
        if let (Some(done), Some(from), Some(pointer)) =
            (left, ui.data(|data| data.get_temp::<u32>(id)), pointer)
        {
            let to = at(pointer);
            let range = (from.min(to), from.max(to));
            shown = Some(range);
            if done {
                action = Some(set(range));
            }
        }
        let right = (response.dragged_by(PointerButton::Secondary))
            .then_some(false)
            .or((response.drag_stopped_by(PointerButton::Secondary)
                || response.secondary_clicked())
            .then_some(true));
        if let (Some(done), Some(range), Some(pointer)) = (right, repeat, pointer) {
            let moved = move_end(range, at(pointer));
            shown = Some(moved);
            if done {
                action = Some(set(moved));
            }
        }
        if response.clicked() && repeat.is_some() {
            shown = None;
            action = Some(Action::ClearRepeat);
        }
        if let Some(range) = shown {
            let shapes = self.range(range);
            ui.painter().set(self.ground, Shape::Vec(shapes));
        }
        action
    }

    /// The measure whose column holds `x`; the first or the last past the band's ends.
    fn measure(&self, x: f32) -> u32 {
        let past = (self.headers.iter()).filter(|r| r.left() <= x).count();
        past.max(1) as u32
    }

    /// The ground and end lines of the measures `a` to `b` that are drawn.
    fn range(&self, (a, b): (u32, u32)) -> Vec<Shape> {
        let column = |m: u32| self.headers.get(m as usize - 1).copied();
        let (Some(start), Some(end)) = (column(a), column(b).or(self.headers.last().copied()))
        else {
            return Vec::new();
        };
        let rect = start.union(end);
        let line = |x: f32| Shape::vline(x, rect.y_range(), Stroke::new(1.0, RANGE));
        vec![
            Shape::rect_filled(rect, 0.0, RANGE.gamma_multiply(0.3)),
            line(rect.left()),
            line(rect.right()),
        ]
    }
}

fn set((a, b): (u32, u32)) -> Action {
    Action::SetRepeat { a, b }
}

/// `range` with its end nearer `measure` moved there; A when both are as near.
fn move_end((a, b): (u32, u32), measure: u32) -> (u32, u32) {
    if measure.abs_diff(a) <= measure.abs_diff(b) {
        (measure, b)
    } else {
        (a, measure)
    }
}
