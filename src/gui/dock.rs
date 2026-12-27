//! The main window as `egui_tiles`: every section is a tab that can be split and moved,
//! or taken out of the tree into its own OS window (`float`).
use super::{Editor, pane_inputs};
use crate::script_ui::Window;
use eframe::egui;
use egui_tiles::{Tile, TileId, Tiles, Tree, UiResponse};
use std::collections::{HashMap, HashSet};
use timeline_view::projection::View;
use title::Labels;

pub(super) mod collapse;
pub(super) mod e2e_engine;
mod extensions;
pub(super) mod file;
mod float;
#[cfg(test)]
pub(super) mod global_keys_tests;
pub(crate) mod gui_cells;
pub(super) mod harness;
mod history;
pub(crate) mod key_regression;
mod monitor;
mod owner;
pub(super) mod persist;
pub(super) mod picker;
pub(super) mod plugin_ui;
pub(crate) mod plugin_ui_regression;
pub(crate) mod regression;
mod script;
mod script_layout;
pub(crate) mod script_regression;
mod show_pane;
mod surface_keys_regression;
mod surface_place;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timeline_load_probe;
pub(crate) mod timeline_refresh_regression;
mod title;
mod update;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Pane {
    Editor,
    Main,
    Timeline,
    Console,
    /// An extension enabled in settings, by its `<dll>/<pane>` name.
    Extension(String),
    ExtensionInstance {
        name: String,
        id: String,
    },
    Scope,
    Log,
    Reference,
    /// A `repl.ui` window, by its id; it lives while the registry has the id.
    Script(String),
    /// A `repl.ui.surface` canvas, by its id.
    Surface(String),
    /// The editor of a plug-in instance, by its id; it lives while the host has it open.
    PluginUi(i32),
}

impl Pane {
    /// Whether something else than the layout decides if the pane exists; no file has it.
    fn is_transient(&self) -> bool {
        matches!(self, Self::Script(_) | Self::Surface(_) | Self::PluginUi(_))
    }
}

/// Where every pane is: in `tree`, or in the tree of an OS window (`floating`).
#[derive(Clone)]
pub(super) struct Layout {
    pub tree: Tree<Pane>,
    /// The OS windows outside the main window, in the order they opened.
    pub floating: Vec<Float>,
    /// Windows opened since the last frame drew them; that frame brings each to the
    /// front once.
    pub fresh: Vec<egui::ViewportId>,
    /// The tabs container the user last clicked in; panes coming back join it.
    active: Option<TileId>,
    /// Where a window is asked to be: outer position, inner size.
    pub placed: HashMap<egui::ViewportId, egui::Rect>,
    /// Where a window was last drawn, in the same terms.
    pub seen: HashMap<egui::ViewportId, egui::Rect>,
    /// Windows asked to be on a monitor; they override `placed`.
    monitor: HashMap<egui::ViewportId, monitor::MonitorPlacement>,
    /// `monitor` on the monitors connected when the layout was read.
    pub resolved: HashMap<egui::ViewportId, [i32; 4]>,
    /// The main window's place in the source: `[main]` of `layout-auto.toml`, or
    /// `[window]` of `config.toml`.
    pub main: crate::config::Window,
    /// The source was switched: the next frame moves the main window to `main` and
    /// closes every OS window, so they open again where the new source puts them
    /// instead of staying where the other source put them.
    pub switched: bool,
    /// The switch leaves the main window alone: moving a maximized window to where it
    /// already is would still restore it down.
    keep_main: bool,
    /// Frames left before the main window's place is taken as the user's again; until
    /// then it can still be where the other source put it.
    main_hold: u8,
    /// The extensions enabled in `config.toml`, in its order; each has a pane.
    pub extensions: Vec<String>,
    /// A complete snapshot in auto layouts, or explicit overrides in config layouts.
    /// Legacy files have no field at all.
    pub inputs: Option<pane_inputs::Inputs>,
    folded_tabs: HashSet<Vec<Pane>>,
    /// Where each surface is, or was when it closed.
    surfaces: surface_place::Places,
    /// Where the main tree was last drawn; a pane docked into an empty tree takes it.
    pub area: Option<egui::Rect>,
}

/// An OS window outside the main window, with a tree of its own.
#[derive(Clone)]
pub(super) struct Float {
    /// The viewport of the pane the window opened with, so a pane floated again gets
    /// its last place back.
    pub id: egui::ViewportId,
    pub tree: Tree<Pane>,
}

impl Float {
    /// A window of one pane.
    pub fn single(pane: Pane) -> Self {
        let mut tiles = Tiles::default();
        let id = pane.viewport();
        let pane = tiles.insert_pane(pane);
        let root = tiles.insert_tab_tile(vec![pane]);
        Self {
            id,
            tree: Tree::new(Self::tree_id(id), root, tiles),
        }
    }

    /// The id of the window's tree. `Id::unique` is a hash of its argument, so the
    /// main tree's id would give tiles of the same number the same widget id here.
    pub fn tree_id(id: egui::ViewportId) -> egui::Id {
        id.0.with("dock")
    }

    /// The window's panes in tree order.
    pub fn panes(&self) -> Vec<Pane> {
        let mut panes = vec![];
        if let Some(root) = self.tree.root {
            collect_panes(&self.tree.tiles, root, &mut panes);
        }
        panes
    }
}

fn collect_panes(tiles: &Tiles<Pane>, id: TileId, panes: &mut Vec<Pane>) {
    match tiles.get(id) {
        Some(Tile::Pane(pane)) => panes.push(pane.clone()),
        Some(Tile::Container(container)) => {
            for &child in container.children() {
                collect_panes(tiles, child, panes);
            }
        }
        None => {}
    }
}

/// Frames after a switch in which the main window may not have moved yet.
const MAIN_HOLD: u8 = 10;

impl Layout {
    /// Asks the main window to be at `main`; without a position it stays where it is.
    fn move_main(&mut self, ctx: &egui::Context) {
        self.main_hold = MAIN_HOLD;
        if std::mem::take(&mut self.keep_main) {
            return;
        }
        let root = egui::ViewportId::ROOT;
        if let Some([x, y]) = self.main.position {
            ctx.send_viewport_cmd_to(root, egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
        }
        let [width, height] = self.main.size;
        let size = egui::vec2(width, height);
        ctx.send_viewport_cmd_to(root, egui::ViewportCommand::InnerSize(size));
    }

    /// Remembers where the main window is, in the terms of `seen`.
    fn see_main(&mut self, ctx: &egui::Context) {
        if self.main_hold > 0 {
            self.main_hold -= 1;
            return;
        }
        let viewport = ctx.input(|input| input.viewport().clone());
        if let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) {
            let rect = egui::Rect::from_min_size(outer.min, inner.size());
            self.seen.insert(egui::ViewportId::ROOT, rect);
        }
    }

    /// The panes of every OS window, window by window.
    pub fn floating_panes(&self) -> Vec<Pane> {
        self.floating.iter().flat_map(Float::panes).collect()
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            tree: Tree::empty(egui::Id::unique("dock")),
            floating: vec![],
            fresh: vec![],
            active: None,
            placed: HashMap::new(),
            seen: HashMap::new(),
            monitor: HashMap::new(),
            resolved: HashMap::new(),
            main: crate::config::Config::default().window,
            switched: false,
            keep_main: false,
            main_hold: 0,
            extensions: vec![],
            inputs: None,
            folded_tabs: HashSet::new(),
            surfaces: Default::default(),
            area: None,
        }
    }
}

/// The editor alone: the layout without a file, and of a file without a tree.
pub(super) fn initial(extensions: &[String]) -> Layout {
    let mut tiles = Tiles::default();
    let pane = tiles.insert_pane(Pane::Editor);
    let root = tiles.insert_tab_tile(vec![pane]);
    Layout {
        tree: Tree::new(egui::Id::unique("dock"), root, tiles),
        extensions: extensions.to_vec(),
        ..Layout::default()
    }
}

/// Borrows the editor for one frame of `Tree::ui` and the floating windows.
pub(super) struct Panes<'a> {
    pub editor: &'a mut Editor,
    pub preparing: bool,
    pub notes: Vec<u8>,
    pub projected: Option<View>,
    /// The registered `repl.ui` windows at the start of the frame.
    pub windows: Vec<Window>,
    pub labels: Labels,
    /// The pane tile clicked this frame (tab or contents).
    touched: Option<TileId>,
    /// The pane tile whose tab menu asked for its own window.
    float: Option<TileId>,
    /// The window whose tree is drawn; clicks and tab menus in an OS window are not the
    /// main tree's.
    window: egui::ViewportId,
    folded_tabs: &'a mut HashSet<Vec<Pane>>,
    collapse: collapse::Frame,
}

impl egui_tiles::Behavior<Pane> for Panes<'_> {
    fn pane_ui(&mut self, ui: &mut egui::Ui, tile: TileId, pane: &mut Pane) -> UiResponse {
        if self.collapsed_body(ui, tile, pane) {
            return UiResponse::None;
        }
        if !self.in_float()
            && ui.input(|input| input.pointer.any_pressed())
            && ui.rect_contains_pointer(ui.max_rect())
        {
            self.touched = Some(tile);
        }
        let frame = if matches!(pane, Pane::Surface(_) | Pane::PluginUi(_)) {
            egui::Frame::NONE
        } else {
            egui::Frame::central_panel(ui.style())
        };
        frame.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.contents(ui, pane);
        });
        UiResponse::None
    }

    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        pane.title(&self.windows, &self.labels).into()
    }

    fn is_tab_closable(&self, tiles: &Tiles<Pane>, tile: TileId) -> bool {
        matches!(tiles.get(tile), Some(Tile::Pane(_)))
    }

    fn on_tab_close(&mut self, tiles: &mut Tiles<Pane>, tile: TileId) -> bool {
        if let Some(Tile::Pane(pane)) = tiles.get(tile) {
            self.close(pane);
        }
        true
    }

    fn on_tab_button(
        &mut self,
        _: &mut Tiles<Pane>,
        tile: TileId,
        response: egui::Response,
    ) -> egui::Response {
        if response.clicked() {
            self.collapse.clicked_tab(tile);
            if !self.in_float() {
                self.touched = Some(tile);
            }
        }
        if self.in_float() {
            return response;
        }
        response.context_menu(|ui| {
            if ui.button(crate::i18n::t("pane_float")).clicked() {
                self.float = Some(tile);
            }
        });
        response
    }

    fn simplification_options(&self) -> egui_tiles::SimplificationOptions {
        collapse::simplification()
    }

    fn is_tab_bar_visible(&self, tile: TileId, _: &egui_tiles::Tabs) -> bool {
        !self.collapse.folded(tile)
    }

    fn tab_bar_left_ui(
        &mut self,
        tiles: &Tiles<Pane>,
        ui: &mut egui::Ui,
        tile: TileId,
        _: &egui_tiles::Tabs,
    ) {
        self.fold_control(tiles, ui, tile);
    }

    fn is_container_resizable(&self, _: &Tiles<Pane>, tile: TileId) -> bool {
        self.collapse.resizable(tile)
    }

    fn cycle_tabs_with_keyboard(&self) -> bool {
        false
    }
}

impl Panes<'_> {
    fn in_float(&self) -> bool {
        self.window != egui::ViewportId::ROOT
    }

    fn contents(&mut self, ui: &mut egui::Ui, pane: &Pane) {
        let preparing = self.preparing;
        match pane {
            Pane::Script(id) => self.script(ui, id),
            Pane::Surface(id) => self.surface(ui, id),
            Pane::PluginUi(instance) => {
                let window = self.window;
                self.editor.plugin_uis.contents(ui, *instance, window);
            }
            // Not disabled while a run is pending: results stay selectable.
            Pane::Console => super::console::show(
                ui,
                self.editor
                    .control
                    .as_ref()
                    .map_or(&[][..], |c| &c.results[..]),
            ),
            Pane::Editor => self.editor.editor_pane(ui, preparing),
            Pane::Main => self
                .editor
                .main_pane(ui, preparing, self.projected.as_ref()),
            Pane::Timeline => self
                .editor
                .timeline_pane(ui, preparing, self.projected.as_ref()),
            _ => {
                if preparing {
                    ui.disable();
                }
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.section(ui, pane));
            }
        }
    }

    fn section(&mut self, ui: &mut egui::Ui, pane: &Pane) {
        match pane {
            Pane::Extension(_) | Pane::ExtensionInstance { .. } => {
                let (name, id) = pane.extension().unwrap();
                self.editor
                    .extension_pane(ui, name, id, &self.notes, self.projected.as_ref());
            }
            Pane::Scope => self.editor.scope_pane(ui),
            Pane::Log => self.editor.log_pane(ui),
            Pane::Reference => self.editor.reference_pane(ui),
            Pane::Editor
            | Pane::Main
            | Pane::Timeline
            | Pane::Console
            | Pane::Script(_)
            | Pane::Surface(_)
            | Pane::PluginUi(_) => {}
        }
    }
}
