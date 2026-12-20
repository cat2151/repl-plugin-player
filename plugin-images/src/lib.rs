//! The images cat-plugin-player saved of plugin editors, read without opening an editor.
//! The app and the extension DLLs each link this crate and share what it keeps in the
//! egui context. Its checks live in the app, as those of the DLLs do.
use eframe::egui::{self, ColorImage, TextureHandle};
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
pub struct Images {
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
    /// `root` is cat-plugin-player's directory. What can't be read there has no image.
    pub fn load(root: &Path) -> Self {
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
        let entries = fs::read(root.join("plugin-list-cache.json")).unwrap_or_default();
        Self::new(pngs, &entries)
    }

    /// `pngs` by file name without its extension; `entries` is a `plugin-list-cache.json`.
    pub fn new(pngs: HashMap<String, ColorImage>, entries: &[u8]) -> Self {
        let mut images = Self {
            pngs,
            ..Self::default()
        };
        if let Ok(entries) = serde_json::from_slice(entries) {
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

    /// The image of a plugin, with its file name without the extension.
    pub fn find(&self, format: &str, id: &str) -> Option<(&str, &ColorImage)> {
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

/// The name cat-plugin-player gave an image before it shared one by name and vendor.
pub fn legacy_identity(format: &str, id: &str) -> String {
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
    egui::Id::unique("plugin-images")
}

/// The images of the context. The first call starts a thread that reads them.
fn cache(ctx: &egui::Context) -> Cache {
    if let Some(cache) = ctx.data(|data| data.get_temp::<Cache>(cache_id())) {
        return cache;
    }
    let cache = Cache::default();
    ctx.data_mut(|data| data.insert_temp(cache_id(), Arc::clone(&cache)));
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        let (ctx, cache) = (ctx.clone(), Arc::clone(&cache));
        std::thread::spawn(move || {
            let _ = cache.set(Images::load(&PathBuf::from(root).join("cat-plugin-player")));
            ctx.request_repaint();
        });
    }
    cache
}

/// Gives the context `images` in place of cat-plugin-player's.
pub fn provide(ctx: &egui::Context, images: Images) {
    ctx.data_mut(|data| data.insert_temp(cache_id(), Cache::new(OnceLock::from(images))));
}

/// The image of a plugin, or nothing while the images are still being read.
pub fn texture(ctx: &egui::Context, format: &str, id: &str) -> Option<TextureHandle> {
    let cache = cache(ctx);
    let (name, image) = cache.get()?.find(format, id)?;
    let texture_id = cache_id().with(name);
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(texture_id)) {
        return Some(texture);
    }
    let texture = ctx.load_texture(name, image.clone(), egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(texture_id, texture.clone()));
    Some(texture)
}
