//! Script canvases. Rust draws regions and captures the pointer;
//! scripts decide what the input means.
use eframe::egui::{self, Color32, Event, Pos2, Rect, Vec2};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, time::Instant};

mod gain_meter;
mod header;
mod keys;
mod label;
mod plugin_image;
mod pulse;

pub(crate) use keys::focus_id;

#[derive(Deserialize)]
struct Definition {
    id: String,
    width: f32,
    height: f32,
    regions: Vec<Region>,
    header: Option<header::Header>,
}

#[derive(Deserialize)]
struct Region {
    rect: [f32; 4],
    color: [u8; 3],
    #[serde(default)]
    cursor: bool,
    #[serde(skip)]
    disabled: bool,
    #[serde(skip)]
    label: Vec<String>,
    #[serde(skip)]
    image: Option<plugin_image::PluginImage>,
    #[serde(skip)]
    pulsed: Option<Instant>,
}

/// What `repl.ui.surface.update` changes in a shown region; what it leaves out stays.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    enabled: Option<bool>,
    label: Option<Vec<String>>,
    image: Option<plugin_image::PluginImage>,
    #[serde(default)]
    pulse: bool,
}

/// A disabled region keeps its hue at this share of its brightness.
const DISABLED_BRIGHTNESS: f32 = 0.25;

struct Surface {
    definition: Definition,
    held: Option<Held>,
    keys: keys::Held,
    hover: Option<Pos2>,
    events: Vec<Value>,
    drawn: bool,
}

struct Held {
    region: usize,
    pointer: Pos2,
    relative: Vec2,
}

thread_local! {
    static SURFACES: RefCell<BTreeMap<String, Surface>> = RefCell::default();
}

pub(super) fn register(input: &Value) -> Result<Value, String> {
    let definition: Definition =
        serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    if definition.id.trim().is_empty()
        || definition.id.len() > 4096
        || !(1.0..=8192.0).contains(&definition.width)
        || !(1.0..=8192.0).contains(&definition.height)
        || definition.regions.is_empty()
        || definition.regions.len() > 128
        || definition.regions.iter().any(|r| {
            let [x, y, w, h] = r.rect;
            x < 0.0
                || y < 0.0
                || w <= 0.0
                || h <= 0.0
                || x + w > definition.width
                || y + h > definition.height
        })
    {
        return Err("Invalid script surface dimensions or regions".into());
    }
    SURFACES.with_borrow_mut(|surfaces| {
        if surfaces.len() >= 32 && !surfaces.contains_key(&definition.id) {
            return Err(super::t("ui_limit").into());
        }
        surfaces.insert(
            definition.id.clone(),
            Surface {
                definition,
                held: None,
                keys: keys::Held::default(),
                hover: None,
                events: Vec::new(),
                drawn: false,
            },
        );
        Ok(Value::Null)
    })
}

pub(super) fn clear() {
    SURFACES.with_borrow_mut(BTreeMap::clear);
}

pub(crate) fn close(id: &str) {
    SURFACES.with_borrow_mut(|surfaces| surfaces.remove(id));
}

pub(super) fn poll(id: &str) -> Value {
    SURFACES.with_borrow_mut(|surfaces| match surfaces.get_mut(id) {
        Some(surface) => {
            let mut frame = json!({"open":true, "events":std::mem::take(&mut surface.events)});
            if let Some(header) = &surface.definition.header {
                frame["checked"] = json!(header.checked);
            }
            frame
        }
        None => json!({"open":false, "events":[]}),
    })
}

pub(super) fn set_title(id: &str, title: String, pad_gain_instance: Option<i32>) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(header) = surfaces
            .get_mut(id)
            .and_then(|s| s.definition.header.as_mut())
        {
            header.title = title;
            if let Some(instance) = pad_gain_instance {
                header.pad_gain_instance = Some(instance);
            }
        }
    });
}

pub(super) fn update(id: &str, regions: &Value) -> Result<(), String> {
    let updates: BTreeMap<usize, Update> =
        serde_json::from_value(regions.clone()).map_err(|e| e.to_string())?;
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surface) = surfaces.get_mut(id) else {
            return Ok(());
        };
        let regions = &mut surface.definition.regions;
        if updates.keys().any(|&index| index >= regions.len()) {
            return Err("Script surface has no such region".into());
        }
        for (index, update) in updates {
            if let Some(enabled) = update.enabled {
                regions[index].disabled = !enabled;
            }
            if let Some(label) = update.label {
                let mask = |line: &String| crate::screen_text::mask(line).into_owned();
                regions[index].label = label.iter().map(mask).collect();
            }
            if update.image.is_some() {
                regions[index].image = update.image;
            }
            if update.pulse {
                regions[index].pulsed = Some(Instant::now());
            }
        }
        Ok(())
    })
}

pub(crate) fn ids() -> Vec<String> {
    SURFACES.with_borrow(|surfaces| surfaces.keys().cloned().collect())
}

pub(crate) fn size(id: &str) -> Option<Vec2> {
    SURFACES.with_borrow(|surfaces| {
        let definition = &surfaces.get(id)?.definition;
        Some(egui::vec2(definition.width, definition.height))
    })
}

pub(crate) fn draw(ui: &mut egui::Ui, id: &str, accepts_input: bool) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surface) = surfaces.get_mut(id) {
            surface.draw(ui, accepts_input);
        }
    });
}

/// Switching tabs stops drawing a canvas. Release its pointer capture even when
/// the button-up event goes to a different pane or viewport.
pub(crate) fn finish_frame() {
    SURFACES.with_borrow_mut(|surfaces| {
        for surface in surfaces.values_mut() {
            if !std::mem::take(&mut surface.drawn) {
                surface.release();
                surface.release_keys();
                surface.hover = None;
            }
        }
    });
}

impl Surface {
    fn draw(&mut self, ui: &mut egui::Ui, accepts_input: bool) {
        self.drawn = true;
        let focus = focus_id(&self.definition.id);
        let pane = ui.available_rect_before_wrap();
        keys::offer_focus(ui, focus, pane);
        if let Some(header) = &mut self.definition.header
            && header.draw(ui, accepts_input)
        {
            self.events.push(json!({"kind":"button"}));
        }
        let available = ui.available_rect_before_wrap();
        let size = egui::vec2(self.definition.width, self.definition.height);
        let scale = (available.width() / size.x).min(available.height() / size.y);
        if scale <= 0.0 {
            self.release();
            self.release_keys();
            return;
        }
        let canvas = Rect::from_center_size(available.center(), size * scale);
        let regions: Vec<_> = self
            .definition
            .regions
            .iter()
            .map(|region| {
                let [x, y, w, h] = region.rect;
                Rect::from_min_size(
                    canvas.min + Vec2::new(x, y) * scale,
                    Vec2::new(w, h) * scale,
                )
            })
            .collect();
        let (focused, down, hover, events) = ui.input(|input| {
            (
                input.focused,
                input.pointer.primary_down(),
                input.pointer.hover_pos(),
                input.events.clone(),
            )
        });
        let mut typing = false;
        if accepts_input && focused {
            let can_press = |pos| {
                ui.clip_rect().contains(pos)
                    && ui
                        .ctx()
                        .layer_id_at(pos)
                        .is_none_or(|layer| layer == ui.layer_id())
            };
            self.capture(&regions, &events, self.hover.or(hover), can_press);
            typing = keys::has_focus(ui, focus, |pos| pane.contains(pos) && can_press(pos));
        }
        if typing {
            let emit = |kind: &str, key: &str| self.events.push(json!({"kind":kind, "key":key}));
            self.keys.take(&events, emit);
        } else {
            self.release_keys();
        }
        self.hover = hover;
        if !accepts_input || !focused || !down {
            self.release();
        }
        ui.allocate_rect(available, egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(available, 0, Color32::from_rgb(17, 20, 27));
        for (index, (region, rect)) in self.definition.regions.iter().zip(regions).enumerate() {
            let [r, g, b] = region.color;
            let mut color = Color32::from_rgb(r, g, b);
            if region.disabled {
                color = Color32::BLACK.lerp_to_gamma(color, DISABLED_BRIGHTNESS);
            }
            painter.rect_filled(rect, 0, color);
            // Over a darkened color the image would be as bright as ever.
            let image = region.image.as_ref().filter(|_| !region.disabled);
            let over_image = image.is_some_and(|image| plugin_image::draw(ui, rect, image));
            let lit = pulse::draw(ui, rect, region.pulsed);
            label::draw(ui, rect, color, over_image || lit, &region.label);
            let held = self.held.as_ref().filter(|held| held.region == index);
            if let Some(held) = held.filter(|_| !region.disabled) {
                painter.rect_stroke(
                    rect,
                    0,
                    egui::Stroke::new(3.0, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                if region.cursor {
                    painter.circle_filled(
                        rect.min + held.relative * rect.size(),
                        7.0,
                        Color32::WHITE,
                    );
                }
            }
        }
    }

    fn capture(
        &mut self,
        regions: &[Rect],
        events: &[Event],
        mut hover: Option<Pos2>,
        can_press: impl Fn(Pos2) -> bool,
    ) {
        for event in events {
            match *event {
                Event::PointerButton { pos, .. } | Event::PointerMoved(pos) => hover = Some(pos),
                Event::PointerGone => hover = None,
                _ => {}
            }
            match *event {
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } if self.held.is_none() && can_press(pos) => {
                    if let Some(index) = regions.iter().position(|rect| rect.contains(pos)) {
                        self.change(regions, "down", index, pos);
                    }
                }
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    ..
                } if can_press(pos) => {
                    if let Some(index) = regions.iter().position(|rect| rect.contains(pos)) {
                        self.change(regions, "secondary", index, pos);
                    }
                }
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page,
                    delta,
                    source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                    ..
                } if delta.y != 0.0 => {
                    if let Some(pos) = hover.filter(|&pos| can_press(pos))
                        && let Some(index) = regions.iter().position(|rect| rect.contains(pos))
                    {
                        self.change(regions, "wheel", index, pos);
                    }
                }
                Event::PointerMoved(pos) => {
                    if let Some(held) = self.held.as_ref().filter(|held| {
                        self.definition.regions[held.region].cursor && pos != held.pointer
                    }) {
                        self.change(regions, "move", held.region, pos);
                    }
                }
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if let Some(held) = &self.held {
                        self.change(regions, "up", held.region, pos);
                    }
                }
                _ => {}
            }
        }
    }

    fn release(&mut self) {
        if let Some(held) = self.held.take() {
            self.emit("up", held.region, held.relative);
        }
    }

    fn release_keys(&mut self) {
        let emit = |kind: &str, key: &str| self.events.push(json!({"kind":kind, "key":key}));
        self.keys.release(emit);
    }

    fn emit(&mut self, kind: &str, region: usize, at: Vec2) {
        self.events
            .push(json!({"kind":kind, "region":region, "x":at.x, "y":at.y}));
    }

    fn change(&mut self, regions: &[Rect], kind: &'static str, region: usize, pos: Pos2) {
        let rect = regions[region];
        let relative = (pos.clamp(rect.min, rect.max) - rect.min) / rect.size();
        self.emit(kind, region, relative);
        match kind {
            "down" | "move" => {
                self.held = Some(Held {
                    region,
                    pointer: pos,
                    relative,
                })
            }
            "up" => self.held = None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
