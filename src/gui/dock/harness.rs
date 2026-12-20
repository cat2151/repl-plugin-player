//! Headless frames of `Editor::dock`: pointer events in, drawn text shapes out.
use super::{Layout, Pane};
use crate::gui::Editor;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2};
use egui_tiles::{Container, LinearDir, Tile, TileId, Tiles, Tree};

pub(in crate::gui) const DEFAULT: Vec2 = egui::vec2(1250.0, 800.0);

/// The pane of keyboard, the extension `config.toml` starts with.
#[cfg(test)]
pub(super) fn keyboard() -> Pane {
    Pane::Extension("builtin/keyboard".into())
}

/// The enabled extensions of `config.toml` as it starts.
pub(super) fn with_keyboard() -> Vec<String> {
    vec!["builtin/keyboard".into()]
}

/// Every fixed pane at once, for tests that need many panes on screen: editor on the
/// left; the right column stacks main over the fixed-height sections, with the console
/// at the bottom right. Shares are pixels (tab bar included) at the default 1250×800
/// window. The enabled fixed extensions sit in order under main.
pub(super) fn every_pane(extensions: &[String]) -> Layout {
    let mut tiles = Tiles::default();
    let tab = |tiles: &mut Tiles<Pane>, pane| {
        let pane = tiles.insert_pane(pane);
        tiles.insert_tab_tile(vec![pane])
    };
    let sections = extensions
        .iter()
        .filter(|name| !crate::extension::is_pane_closable(name, None))
        .map(|name| (Pane::Extension(name.clone()), 126.0));
    let column: Vec<_> = [(Pane::Main, 90.0), (Pane::Timeline, 160.0)]
        .into_iter()
        .chain(sections)
        .chain([
            (Pane::Scope, 144.0),
            (Pane::Log, 96.0),
            (Pane::Reference, 84.0),
            (Pane::Console, 98.0),
        ])
        .map(|(pane, share)| (tab(&mut tiles, pane), share))
        .collect();
    let editor = tab(&mut tiles, Pane::Editor);
    let right = tiles.insert_vertical_tile(column.iter().map(|(id, _)| *id).collect());
    share(&mut tiles, right, &column);
    let root = tiles.insert_horizontal_tile(vec![editor, right]);
    share(&mut tiles, root, &[(editor, 630.0), (right, 620.0)]);
    Layout {
        tree: Tree::new(egui::Id::unique("dock"), root, tiles),
        extensions: extensions.to_vec(),
        ..Layout::default()
    }
}

fn share(tiles: &mut Tiles<Pane>, linear: TileId, shares: &[(TileId, f32)]) {
    if let Some(Tile::Container(Container::Linear(linear))) = tiles.get_mut(linear) {
        for &(child, share) in shares {
            linear.shares.set_share(child, share);
        }
    }
}

/// `layout-auto.toml` in `directory` with every pane, for a source test that needs them.
#[cfg(test)]
pub(super) fn write_every_pane(directory: &std::path::Path, extensions: &[String]) {
    std::fs::create_dir_all(directory).unwrap();
    let text = super::file::write(&every_pane(extensions));
    std::fs::write(directory.join("layout-auto.toml"), text).unwrap();
}

pub(in crate::gui) struct Harness {
    pub ctx: egui::Context,
    pub editor: Editor,
    shapes: Vec<egui::epaint::ClippedShape>,
    /// The images the last frame uploaded to textures.
    pub images: Vec<egui::epaint::ImageDelta>,
    /// Every viewport command the frames sent, oldest first.
    pub commands: Vec<(egui::ViewportId, egui::ViewportCommand)>,
}

impl Harness {
    /// Every pane with keyboard, the extension `config.toml` starts with.
    pub fn new() -> Self {
        Self::with_extensions(&with_keyboard())
    }

    /// Every pane with the enabled `extensions`.
    pub fn with_extensions(extensions: &[String]) -> Self {
        let ctx = egui::Context::default();
        crate::i18n::fonts(&ctx);
        let missing = std::env::temp_dir().join("rpp-dock-test-absent");
        let settings = super::super::settings::Settings::new(
            Ok(missing.join("status.json")),
            Ok(missing.join("config.toml")),
        );
        let layout = every_pane(extensions);
        let editor = Editor::new(vec![], settings, None, layout);
        Self {
            ctx,
            editor,
            shapes: vec![],
            images: vec![],
            commands: vec![],
        }
    }

    pub fn frame(&mut self, size: Vec2, events: Vec<Event>) {
        let editor = &mut self.editor;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                // The parts of `App::ui` that run the editor's requests.
                let ctx = ui.ctx().clone();
                editor.take_scripted_edits(&ctx);
                editor.take_global_keys(&ctx);
                editor.run_key_scripts(&ctx);
                editor.run_queued(&ctx);
                editor.apply_extension_enables();
                editor.dock(ui, editor.snippet_execution.is_pending(), false);
                editor.snippet_execution.show_overlay(&ctx);
                editor.settings.show(&ctx, &mut editor.extensions);
                editor.help.show(&ctx);
                editor.place_plugin_containers(&ctx);
            },
        );
        self.shapes = output.shapes.clone();
        self.images = output
            .textures_delta
            .set
            .values()
            .flatten()
            .cloned()
            .collect();
        for (id, viewport) in &output.viewport_output {
            let sent = viewport
                .commands
                .iter()
                .map(|command| (*id, command.clone()));
            self.commands.extend(sent);
        }
        output.drop_without_applying_deltas();
    }

    pub fn settle(&mut self, size: Vec2) {
        for _ in 0..4 {
            self.frame(size, vec![]);
        }
    }

    /// The topmost drawn text equal to `needle`.
    pub fn text(&self, needle: &str) -> Option<Rect> {
        self.text_rects(needle).into_iter().next()
    }

    pub fn text_rects(&self, needle: &str) -> Vec<Rect> {
        fn find(shape: &Shape, needle: &str, found: &mut Vec<Rect>) {
            match shape {
                Shape::Text(text) if text.galley.text() == needle => {
                    found.push(Rect::from_min_size(text.pos, text.galley.size()));
                }
                Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, needle, found)),
                _ => {}
            }
        }
        let mut found = vec![];
        for shape in &self.shapes {
            find(&shape.shape, needle, &mut found);
        }
        found.sort_by(|a, b| a.top().total_cmp(&b.top()));
        found
    }

    pub fn shapes(&self) -> &[egui::epaint::ClippedShape] {
        &self.shapes
    }

    pub fn click(&mut self, at: Pos2, button: PointerButton) {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(DEFAULT, vec![Event::PointerMoved(at)]);
        self.frame(DEFAULT, vec![press(true)]);
        self.frame(DEFAULT, vec![press(false)]);
        self.settle(DEFAULT);
    }

    /// Presses at `from`, moves to `to` over a few frames and releases there.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        let press = |at, pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(DEFAULT, vec![Event::PointerMoved(from)]);
        self.frame(DEFAULT, vec![press(from, true)]);
        for step in 1..=6 {
            let at = from.lerp(to, step as f32 / 6.0);
            self.frame(DEFAULT, vec![Event::PointerMoved(at)]);
        }
        self.frame(DEFAULT, vec![press(to, false)]);
        self.settle(DEFAULT);
    }

    pub fn click_text(&mut self, needle: &str, button: PointerButton) -> Result<(), String> {
        let rect = self
            .text(needle)
            .ok_or(format!("{needle:?} is not drawn"))?;
        self.click(rect.center(), button);
        Ok(())
    }

    /// The tab's menu item that moves `pane` into its own window.
    pub fn float(&mut self, pane: &Pane) -> Result<(), String> {
        let labels = self.editor.labels(&self.editor.layout);
        let title = pane.title(&crate::script_ui::snapshot(), &labels);
        self.click_text(&title, PointerButton::Secondary)?;
        self.click_text(crate::i18n::t("pane_float"), PointerButton::Primary)
    }

    /// The button in the only floating window that puts its pane back.
    pub fn dock(&mut self) -> Result<(), String> {
        self.click_text(crate::i18n::t("pane_dock"), PointerButton::Primary)
    }

    /// Makes the pane's section of its column taller, as dragging its edge does. Beside
    /// the fixed panes a docked pane can be too short to show the widgets a test clicks,
    /// and a click on text below the edge lands in the next pane.
    pub fn heighten(&mut self, pane: &Pane) -> Result<(), String> {
        let tiles = &mut self.editor.layout.tree.tiles;
        let mut child = tiles.find_pane(pane).ok_or("The pane is not docked")?;
        while let Some(parent) = tiles.parent_of(child) {
            if let Some(Tile::Container(Container::Linear(linear))) = tiles.get_mut(parent)
                && linear.dir == LinearDir::Vertical
            {
                let share = linear.shares[child];
                linear.shares.set_share(child, 4.0 * share);
                self.settle(DEFAULT);
                return Ok(());
            }
            child = parent;
        }
        Err("The pane is in no column".into())
    }

    pub fn in_tree(&self, pane: &Pane) -> bool {
        self.editor.layout.tree.tiles.find_pane(pane).is_some()
    }
}
