//! Pane headers, focus and folding for each dock window.
use super::{Pane, Panes};
use crate::i18n::t;
use eframe::egui;
use egui_tiles::{Behavior, SimplificationOptions, TileId, Tiles, Tree};
use std::collections::{HashMap, HashSet};

mod geometry;
mod keys;
pub(super) mod saved;

use geometry::Group;

#[derive(Default)]
pub(in crate::gui) struct State {
    focused: HashMap<egui::Id, Pane>,
    finder: Option<keys::Finder>,
    finder_history: keys::History,
    reveal_editor: bool,
}

impl State {
    pub(in crate::gui) fn reveal_editor(&mut self) {
        self.reveal_editor = true;
    }

    pub(super) fn revealing_editor(&self) -> bool {
        self.reveal_editor
    }
}

#[derive(Default)]
pub(super) struct Frame {
    groups: Vec<Group>,
    folded: HashSet<TileId>,
    fixed_splits: HashSet<TileId>,
    clicked: Option<TileId>,
    header_focus: Option<TileId>,
    toggle: Option<TileId>,
    hovered_fold: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Left,
    Right,
}

pub(super) fn simplification() -> SimplificationOptions {
    SimplificationOptions {
        all_panes_must_have_tabs: true,
        ..Default::default()
    }
}

impl Frame {
    pub(super) fn folded(&self, tile: TileId) -> bool {
        self.folded.contains(&tile)
    }

    pub(super) fn resizable(&self, tile: TileId) -> bool {
        !self.fixed_splits.contains(&tile)
    }

    pub(super) fn clicked_tab(&mut self, tab: TileId) {
        self.clicked = Some(tab);
    }

    pub(super) fn cycle_tabs(&self) -> bool {
        !self.hovered_fold
    }

    fn group(&self, tile: TileId) -> Option<&Group> {
        self.groups.iter().find(|group| group.tile == tile)
    }

    fn active_group(&self, tab: TileId) -> Option<&Group> {
        self.groups.iter().find(|group| group.active == tab)
    }

    fn sync(&mut self, folded_tabs: &HashSet<Vec<Pane>>) {
        self.folded.clear();
        if self.groups.len() > 1 {
            self.folded.extend(
                self.groups
                    .iter()
                    .filter(|g| folded_tabs.contains(&g.members))
                    .map(|g| g.tile),
            );
        }
    }
}

impl Panes<'_> {
    pub(super) fn draw_tree(&mut self, tree: &mut Tree<Pane>, ui: &mut egui::Ui, shortcuts: bool) {
        tree.simplify(&simplification());
        let editor_tab = self.editor_tab(tree, ui);
        self.collapse = Frame {
            groups: geometry::groups(tree),
            ..Frame::default()
        };
        let host = tree.id();
        if let Some((group, reveal)) = editor_tab
            .and_then(|(tab, reveal)| self.collapse.active_group(tab).map(|group| (group, reveal)))
            .filter(|_| self.collapse.groups.len() > 1)
        {
            if reveal {
                self.folded_tabs.remove(&group.members);
            }
            self.editor
                .pane_collapse
                .focused
                .insert(host, group.key.clone());
        }
        self.collapse.sync(self.folded_tabs);
        let mut focus = self.focused_group(host);
        if self.collapse.groups.len() > 1 && shortcuts {
            self.fold_shortcuts(ui, host, &mut focus);
        }
        let bar = self.tab_bar_height(ui.style());
        let gap = self.gap_width(ui.style());
        let original = geometry::apply(tree, &mut self.collapse, ui.available_size(), bar, gap);
        tree.ui(self, ui);
        if tree.dragged_id(ui.ctx()).is_some() {
            self.editor.plugin_uis.dragging.insert(self.window);
        }
        geometry::restore(tree, original, ui.ctx());
        if let Some(tab) = self.collapse.clicked {
            if let Some(group) = self.collapse.groups.iter().find(|g| g.contains(tree, tab)) {
                focus = Some(group.tile);
            }
            if tree.tiles.get_pane(&tab) != Some(&Pane::Editor) {
                ui.memory_mut(|memory| memory.surrender_focus(egui::Id::unique("script_text")));
            }
        }
        if let Some(tile) = self
            .collapse
            .header_focus
            .filter(|tile| Some(*tile) != focus)
        {
            self.focus_widget(ui, tile);
            focus = Some(tile);
        }
        if let Some(tile) = self.collapse.toggle {
            self.toggle_fold(ui, tile, &mut focus);
        }
        if shortcuts {
            self.show_fold_finder(ui, tree, &mut focus);
        }
        if let Some(group) = focus.and_then(|tile| self.collapse.group(tile)) {
            if ui.is_enabled() && self.collapse.groups.len() > 1 {
                self.editor
                    .pane_collapse
                    .focused
                    .insert(host, group.key.clone());
            }
            let framed =
                self.collapse.groups.len() > 1 && !self.folded_tabs.contains(&group.members);
            if let Some(rect) = tree.tiles.rect(group.tile).filter(|_| framed) {
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    egui::Stroke::new(1.5, ui.visuals().selection.stroke.color),
                    egui::StrokeKind::Inside,
                );
            }
        } else if ui.is_enabled() {
            self.editor.pane_collapse.focused.remove(&host);
        }
    }

    pub(super) fn collapsed_body(&mut self, ui: &mut egui::Ui, tile: TileId, pane: &Pane) -> bool {
        let Some((group, side)) = self.collapse.active_group(tile).map(|g| (g.tile, g.side)) else {
            return false;
        };
        if !self.collapse.folded(group) {
            if ui.input(|input| input.pointer.any_pressed())
                && ui.rect_contains_pointer(ui.max_rect())
                && ui.is_enabled()
            {
                self.collapse.clicked = Some(tile);
            }
            return false;
        }
        let mut rect = ui.max_rect();
        self.collapse.hovered_fold |= ui.rect_contains_pointer(rect);
        let bar = self.tab_bar_height(ui.style());
        match side {
            Side::Top => rect.set_height(rect.height().min(bar)),
            Side::Left | Side::Right => rect.set_width(rect.width().min(bar)),
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, self.tab_bar_color(ui.visuals()));
        let response = ui.interact(rect, ui.scope_id().with("unfold"), egui::Sense::click());
        let title = pane.title(&self.windows, &self.labels);
        let button = egui::Rect::from_min_size(rect.min, egui::Vec2::splat(bar));
        chevron(ui, &painter, &response, button, side, true);
        if side == Side::Top {
            painter.text(
                egui::pos2(button.right() + 4.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::TextStyle::Button.resolve(ui.style()),
                ui.visuals().text_color(),
            );
            response.clone().on_hover_text(t("pane_unfold"));
        } else {
            paint_side_title(ui, &painter, rect, button.bottom(), &title);
            response
                .clone()
                .on_hover_text(format!("{title}\n{}", t("pane_unfold")));
        }
        if response.clicked() {
            self.collapse.toggle = Some(group);
        }
        true
    }

    pub(super) fn fold_control(&mut self, tiles: &Tiles<Pane>, ui: &mut egui::Ui, tile: TileId) {
        if self.collapse.groups.len() < 2 {
            return;
        }
        let Some(group) = self.collapse.group(tile) else {
            return;
        };
        let bar = self.tab_bar_height(ui.style());
        let (button, response) =
            ui.allocate_exact_size(egui::Vec2::splat(bar), egui::Sense::click());
        chevron(ui, ui.painter(), &response, button, group.side, false);
        if response.on_hover_text(t("pane_fold")).clicked() {
            self.collapse.toggle = Some(tile);
        }
        if let Some(mut header) = tiles.rect(tile) {
            header.set_height(bar);
            let other_header_press = ui.input(|input| {
                input.pointer.primary_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !button.contains(pos))
            }) && ui.rect_contains_pointer(header);
            if other_header_press && ui.is_enabled() {
                self.collapse.header_focus = Some(tile);
            }
        }
    }
}

fn paint_side_title(
    ui: &egui::Ui,
    painter: &egui::Painter,
    strip: egui::Rect,
    button_bottom: f32,
    title: &str,
) {
    let padding = 4.0;
    let top = button_bottom + padding;
    let length = strip.bottom() - top - padding;
    if length <= 0.0 {
        return;
    }
    let font = egui::TextStyle::Button.resolve(ui.style());
    let color = ui.visuals().text_color();
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(length);
    let galley = painter.layout_job(job);
    let pos = egui::pos2(strip.center().x + galley.size().y * 0.5, top);
    painter.add(
        egui::epaint::TextShape::new(pos, galley, color).with_angle(std::f32::consts::FRAC_PI_2),
    );
}

fn chevron(
    ui: &egui::Ui,
    painter: &egui::Painter,
    response: &egui::Response,
    button: egui::Rect,
    side: Side,
    folded: bool,
) {
    use std::f32::consts::FRAC_PI_2;
    let angle = match (side, folded) {
        (Side::Top, false) => 0.0,
        (Side::Left, false) | (Side::Right, true) => FRAC_PI_2,
        (Side::Top | Side::Left, true) | (Side::Right, false) => -FRAC_PI_2,
    };
    let visual = ui.style().interact(response);
    let half = button.height() * 0.2 + visual.expansion;
    let rotate = egui::emath::Rot2::from_angle(angle);
    let points = [(-half, -half * 0.5), (0.0, half * 0.5), (half, -half * 0.5)]
        .map(|(x, y)| button.center() + rotate * egui::vec2(x, y));
    painter.add(egui::Shape::line(
        points.to_vec(),
        egui::Stroke::new(1.75, visual.fg_stroke.color),
    ));
}

#[cfg(test)]
mod tests;
