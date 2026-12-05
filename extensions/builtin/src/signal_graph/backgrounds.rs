//! Read cat-plugin-player's thumbnail cache without opening plugin editors.
use super::layout::Node;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, Ui};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

type Cache = Arc<OnceLock<Images>>;

#[derive(Default)]
struct Images {
    pngs: HashMap<String, ColorImage>,
    by_format: HashMap<String, HashMap<String, String>>,
}

#[derive(Deserialize)]
struct Entry {
    plugin: Plugin,
}

#[derive(Deserialize)]
struct Plugin {
    format: String,
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    vendor: String,
}

impl Images {
    fn load(root: &Path) -> Self {
        let pngs = fs::read_dir(root.join("plugin-icons"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let stem = name.strip_suffix(".png")?;
                Some((stem.to_owned(), read_png(&entry.path())?))
            })
            .collect();
        let mut images = Self {
            pngs,
            ..Self::default()
        };
        if let Some(entries) = fs::read(root.join("plugin-list-cache.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<Entry>>(&bytes).ok())
        {
            images.index(entries);
        }
        images
    }

    fn index(&mut self, mut entries: Vec<Entry>) {
        // Match cat-plugin-player's order for old images shared by CLAP and VST3.
        entries.sort_by(|a, b| {
            (&a.plugin.format, &a.plugin.id).cmp(&(&b.plugin.format, &b.plugin.id))
        });
        let mut groups = BTreeMap::<String, Vec<Plugin>>::new();
        for Entry { plugin } in entries {
            let identity = identity(&plugin.format, &plugin.id, &plugin.name, &plugin.vendor);
            groups.entry(identity).or_default().push(plugin);
        }
        for (identity, plugins) in groups {
            let image = self
                .pngs
                .contains_key(&identity)
                .then_some(identity)
                .or_else(|| {
                    plugins.iter().find_map(|plugin| {
                        let legacy = legacy_identity(&plugin.format, &plugin.id);
                        self.pngs.contains_key(&legacy).then_some(legacy)
                    })
                });
            if let Some(image) = image {
                for plugin in plugins {
                    self.by_format
                        .entry(plugin.format)
                        .or_default()
                        .insert(plugin.id, image.clone());
                }
            }
        }
    }

    fn find(&self, format: &str, id: &str) -> Option<(&str, &ColorImage)> {
        if self.pngs.is_empty() {
            return None;
        }
        if let Some(name) = self.by_format.get(format).and_then(|ids| ids.get(id)) {
            return self
                .pngs
                .get_key_value(name)
                .map(|(key, image)| (key.as_str(), image));
        }
        // Individual images and legacy images for the exact plugin need no catalog.
        [identity(format, id, "", ""), legacy_identity(format, id)]
            .iter()
            .find_map(|name| self.pngs.get_key_value(name))
            .map(|(key, image)| (key.as_str(), image))
    }
}

// Filenames follow cat-plugin-player/src/plugin_icon_store.rs.
fn identity(format: &str, id: &str, name: &str, vendor: &str) -> String {
    let name = name.trim().to_lowercase();
    let vendor = vendor.trim().to_lowercase();
    let (prefix, parts) = if name.is_empty() || vendor.is_empty() {
        ("individual", [format, id])
    } else {
        ("shared", [name.as_str(), vendor.as_str()])
    };
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    format!("{prefix}-{:x}", hash.finalize())
}

fn legacy_identity(format: &str, id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update((format.len() as u64).to_le_bytes());
    hash.update(format.as_bytes());
    hash.update(id.as_bytes());
    format!("{:x}", hash.finalize())
}

fn read_png(path: &Path) -> Option<ColorImage> {
    let file = BufReader::new(File::open(path).ok()?);
    let mut reader = image::ImageReader::with_format(file, image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(192);
    limits.max_image_height = Some(128);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.into_rgba8();
    let count = u64::from(rgba.width()) * u64::from(rgba.height());
    let white = rgba
        .pixels()
        .filter(|pixel| pixel.0[..3].iter().all(|&value| value >= 245))
        .count() as u64;
    (white * 100 < count * 98).then(|| {
        ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        )
    })
}

fn cache_id() -> egui::Id {
    egui::Id::unique("signal-flow-plugin-images")
}

pub(super) fn start(ctx: &egui::Context) {
    let id = cache_id();
    if ctx.data(|data| data.get_temp::<Cache>(id)).is_some() {
        return;
    }
    let cache = Cache::default();
    ctx.data_mut(|data| data.insert_temp(id, Arc::clone(&cache)));
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let images = Images::load(&PathBuf::from(root).join("cat-plugin-player"));
            let _ = cache.set(images);
            ctx.request_repaint();
        });
    }
}

pub(super) fn paint(ui: &Ui, node: &Node, bounds: Rect) -> bool {
    let (Some(format), Some(id)) = (&node.plugin_format, &node.plugin_id) else {
        return false;
    };
    let cache = ui.data(|data| data.get_temp::<Cache>(cache_id()));
    let Some((name, image)) = cache
        .as_ref()
        .and_then(|cache| cache.get())
        .and_then(|images| images.find(format, id))
    else {
        return false;
    };
    let texture_id = cache_id().with(name);
    let texture = ui.data(|data| data.get_temp::<TextureHandle>(texture_id));
    let texture = texture.unwrap_or_else(|| {
        let texture = ui
            .ctx()
            .load_texture(name, image.clone(), egui::TextureOptions::LINEAR);
        ui.data_mut(|data| data.insert_temp(texture_id, texture.clone()));
        texture
    });
    let size = texture.resolution_vec2();
    let size = size * (bounds.width() / size.x).min(bounds.height() / size.y);
    let center = egui::pos2(bounds.right() - size.x * 0.5, bounds.center().y);
    ui.painter().image(
        texture.id(),
        Rect::from_center_size(center, size),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE.gamma_multiply(if node.bypassed { 0.32 } else { 0.75 }),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal_graph::{layout::Lane, paint_node, Colors, NodeStyle};
    use egui::{emath::TSTransform, Shape};
    use repl_extension_api::signal_graph::{Endpoint, Track};
    use serde_json::json;

    #[test]
    fn signal_graph_paints_a_shared_thumbnail_behind_the_plugin_label() {
        // cat-plugin-player's shared filename for "Synth" by "Vendor".
        let name = "shared-221fc7c5aca0443d6f3bacc06a181570a83b7bae8b4661d72fc67016cee66f6b";
        let image = ColorImage::filled([30, 20], Color32::BLUE);
        let mut images = Images::default();
        images.pngs.insert(name.into(), image.clone());
        images.pngs.insert(legacy_identity("VST3", "vst-id"), image);
        let entries = || {
            serde_json::from_value(json!([
                {"plugin": {"format":"CLAP","id":"clap-id","name":" Synth ","vendor":"Vendor"}},
                {"plugin": {"format":"VST3","id":"vst-id","name":"synth","vendor":"vendor"}}
            ]))
            .unwrap()
        };
        images.index(entries());
        assert_eq!(images.find("CLAP", "clap-id").unwrap().0, name);
        assert_eq!(images.find("VST3", "vst-id").unwrap().0, name);
        assert!(images.find("CLAP", "unknown").is_none());

        let cache = Cache::default();
        assert!(cache.set(images).is_ok());
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.insert_temp(cache_id(), cache));

        let track: Track = serde_json::from_value(json!({
            "nodes": [{"id":"instrument","name":"Synth","plugin_format":"CLAP",
                       "plugin_id":"clap-id","bypassed":false}],
            "inputs":0,"outputs":0,"muted":false,"solo":false
        }))
        .unwrap();
        let mut lane = Lane::new(&track, "Track".into(), egui::Id::unique("track"), false);
        let node = lane
            .nodes
            .get_mut(&Endpoint::Node {
                id: "instrument".into(),
            })
            .unwrap();
        node.rect = Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(124.0, 42.0));
        let colors = Colors {
            audio: Color32::BLUE,
            event: Color32::RED,
            pulse: Color32::WHITE,
        };

        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_node(
                ui,
                node,
                TSTransform::IDENTITY,
                colors,
                None,
                false,
                NodeStyle::plain(0.0),
            );
        });
        let (image_index, image_bounds) = output
            .shapes
            .iter()
            .enumerate()
            .find_map(|(i, shape)| match &shape.shape {
                Shape::Mesh(mesh) => Some((i, mesh.calc_bounds())),
                _ => None,
            })
            .unwrap();
        let label_index = output
            .shapes
            .iter()
            .position(
                |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "Synth"),
            )
            .unwrap();
        assert!(image_index < label_index);
        assert!(node.rect.contains_rect(image_bounds));
        assert_eq!(image_bounds.width() / image_bounds.height(), 1.5);
        output.drop_without_applying_deltas();

        let mut images = Images::default();
        let legacy = legacy_identity("VST3", "vst-id");
        images
            .pngs
            .insert(legacy.clone(), ColorImage::filled([2, 2], Color32::BLUE));
        images.index(entries());
        assert_eq!(images.find("CLAP", "clap-id").unwrap().0, legacy);
    }
}
