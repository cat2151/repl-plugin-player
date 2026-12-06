//! The mascot pane and its server: the timeline is published to the server every frame
//! while the pane is in the layout, and the server's frames are drawn. The server picks the
//! PNG and geometry. Keep them together through image loading.
mod feed;
mod image_loader;
mod playback;
mod probe;

pub(super) use playback::{exit, input_singers, shown, update};

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, TextureHandle};
use feed::{Feed, Frame, Sample};
use image_loader::Loader;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) fn show(ui: &mut egui::Ui, _: &repl_extension_api::Frame) {
    show_feed(ui, feed::MAPPING, feed::MUTEX);
}

// Used by the host's headless test with a separate publisher and private object names.
#[no_mangle]
pub fn repl_mascot_probe(ui: &mut egui::Ui, mapping: &str, mutex: &str, node: Option<Rect>) {
    if let Some(bounds) = node {
        if let Some(portrait) = sample(ui, mapping, mutex) {
            portrait.paint_crop(ui, bounds);
        }
    } else {
        show_feed(ui, mapping, mutex);
    }
}

fn show_feed(ui: &mut egui::Ui, mapping: &str, mutex: &str) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    if let Some(portrait) = sample(ui, mapping, mutex) {
        draw(ui, rect, &portrait.frame, &portrait.texture);
    }
}

pub(super) fn portrait(ui: &egui::Ui) -> Option<Portrait> {
    sample(ui, feed::MAPPING, feed::MUTEX)
}

fn sample(ui: &egui::Ui, mapping: &str, mutex: &str) -> Option<Portrait> {
    let id = egui::Id::unique(("mascot", mapping));
    let pane = ui.data_mut(|data| data.get_temp_mut_or_default::<Arc<Mutex<Pane>>>(id).clone());
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    let mut pane = pane.lock().unwrap();
    pane.update(ui.ctx(), mapping, mutex);
    pane.shown.clone()
}

#[derive(Clone)]
pub(super) struct Portrait {
    frame: Arc<Frame>,
    texture: TextureHandle,
}

impl Portrait {
    pub(super) fn matches(&self, character: &str) -> bool {
        !character.is_empty() && self.frame.psd_path_in_zip.contains(character)
    }

    pub(super) fn paint_crop(&self, ui: &egui::Ui, bounds: Rect) {
        let uv = rect_from_array(self.frame.portrait_uv);
        let size = self.texture.resolution_vec2() * uv.size();
        let size = size * (bounds.width() / size.x).min(bounds.height() / size.y);
        let center = egui::pos2(bounds.right() - size.x * 0.5, bounds.center().y);
        ui.painter().image(
            self.texture.id(),
            Rect::from_center_size(center, size),
            uv,
            Color32::WHITE.gamma_multiply(0.75),
        );
    }
}

#[derive(Default)]
struct Pane {
    feed: Feed,
    writer: Option<u32>,
    loader: Option<Loader>,
    textures: VecDeque<(String, TextureHandle)>,
    shown: Option<Portrait>,
}

impl Pane {
    fn update(&mut self, ctx: &egui::Context, mapping: &str, mutex: &str) {
        match self.feed.sample(mapping, mutex) {
            Sample::Clear => {
                self.shown = None;
                // A clear can also be a disconnect. Drop textures so a new
                // publisher can reuse the same PNG paths with fresh contents.
                self.reset_images(None);
            }
            Sample::Keep => {}
            Sample::Frame(frame) => {
                if self.writer != Some(frame.writer_pid) {
                    self.reset_images(Some(frame.writer_pid));
                }
                self.update_image(ctx, frame);
            }
        }
    }

    fn reset_images(&mut self, writer: Option<u32>) {
        self.writer = writer;
        self.loader = None;
        self.textures.clear();
        self.shown = None;
    }

    fn update_image(&mut self, ctx: &egui::Context, frame: Frame) {
        if let Some(loader) = &mut self.loader {
            if let Some((path, pixels)) = loader.take() {
                let texture = ctx.load_texture(&path, pixels, egui::TextureOptions::LINEAR);
                self.textures.push_front((path, texture));
                self.textures.truncate(16);
            }
        }
        if let Some(index) = self
            .textures
            .iter()
            .position(|(path, _)| *path == frame.png_path)
        {
            let entry = self.textures.remove(index).unwrap();
            self.shown = Some(Portrait {
                frame: Arc::new(frame),
                texture: entry.1.clone(),
            });
            self.textures.push_front(entry);
        } else {
            self.loader
                .get_or_insert_with(Loader::start)
                .request(frame.png_path);
        }
    }
}

fn draw(ui: &egui::Ui, pane: Rect, frame: &Frame, texture: &TextureHandle) {
    let view = rect_from_array(frame.view_rect);
    let scale = (pane.width() / view.width()).min(pane.height() / view.height());
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let image = rect_from_array(frame.image_rect);
    let canvas = Rect::from_center_size(pane.center(), view.size() * scale);
    let rect = Rect::from_min_max(
        canvas.min + (image.min - view.min) * scale,
        canvas.min + (image.max - view.min) * scale,
    );
    let painter = ui.painter().with_clip_rect(canvas);
    if let Some(bend) = frame.bend_offset_x {
        painter.add(egui::Shape::mesh(bent_image(
            texture.id(),
            rect,
            bend * scale,
        )));
    } else {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

fn rect_from_array([left, top, right, bottom]: [f32; 4]) -> Rect {
    Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
}

fn bent_image(texture: egui::TextureId, rect: Rect, bend: f32) -> Mesh {
    // Match the sampling grid and deformation in the server's always_bend::mesh.
    const ROWS: u32 = 12;
    const COLUMNS: u32 = 4;
    let mut mesh = Mesh::with_texture(texture);
    for row in 0..=ROWS {
        let v = row as f32 / ROWS as f32;
        for column in 0..=COLUMNS {
            let u = column as f32 / COLUMNS as f32;
            let x = rect.left() + rect.width() * u + bend * (1.0 - v).powi(2) * 4.0 * u * (1.0 - u);
            let y = rect.top() + rect.height() * v;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(x, y),
                uv: Pos2::new(u, v),
                color: Color32::WHITE,
            });
            if row < ROWS && column < COLUMNS {
                let a = row * (COLUMNS + 1) + column;
                let b = a + COLUMNS + 1;
                mesh.indices
                    .extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
            }
        }
    }
    mesh
}
