use super::layout::{Lane, Node};
use eframe::egui::{self, vec2, Id, Pos2, Rect, Response, Tooltip, Ui};
use repl_extension_api::signal_graph::{Clip, ClipKind, Endpoint};

pub(super) fn button(response: &Response, content: impl FnOnce(&mut Ui)) {
    let ctx = &response.ctx;
    let style = ctx.global_style();
    // egui gives the previous tooltip owner priority across frames, even when
    // the pointer has already moved to this button. Use its grace period to
    // hand off to the hovered button immediately.
    let handoff = response.hovered()
        && !egui::Popup::is_any_open(ctx)
        && Tooltip::seconds_since_last_tooltip(ctx) < style.interaction.tooltip_grace_time
        && ctx.input(|input| {
            !input.pointer.any_down()
                && input.time_since_last_scroll() >= style.interaction.tooltip_delay
                && input.pointer.time_since_last_click()
                    >= input.pointer.time_since_last_movement() + 0.1
        });
    if response.enabled() && (handoff || Tooltip::should_show_tooltip(response, true)) {
        Tooltip::for_widget(response).show(content);
    }
}

#[derive(Clone, Copy)]
pub struct End<'a> {
    node: &'a Node,
    lane: Option<&'a str>,
    clips: Option<&'a [Clip]>,
    bus: u32,
}

impl<'a> End<'a> {
    pub fn new(node: &'a Node, bus: u32) -> Self {
        Self {
            node,
            lane: None,
            clips: None,
            bus,
        }
    }

    pub fn in_lane(lane: &'a Lane<'_>, endpoint: &Endpoint, bus: u32) -> Option<Self> {
        Some(Self {
            node: lane.nodes.get(endpoint)?,
            lane: Some(&lane.label),
            clips: if *endpoint == Endpoint::Input {
                lane.clips
            } else {
                None
            },
            bus,
        })
    }

    fn show(self, ui: &mut Ui, source: bool, event: bool, ja: bool) {
        ui.set_max_width(190.0);
        ui.strong(match (source, ja) {
            (true, true) => "接続元",
            (false, true) => "接続先",
            (true, false) => "From",
            (false, false) => "To",
        });
        if let Some(lane) = self.lane {
            ui.label(lane);
        }
        node_details(ui, self.node, self.clips, Some((event, self.bus)), ja);
    }
}

pub fn node_details(
    ui: &mut Ui,
    node: &Node,
    clips: Option<&[Clip]>,
    port: Option<(bool, u32)>,
    ja: bool,
) {
    if let Some(format) = &node.plugin_format {
        ui.strong(format!("{} ({format})", node.label));
    } else {
        ui.strong(&node.label);
    }
    if let Some(patch) = &node.patch_name {
        ui.label(patch);
    }
    if let Some((event, bus)) = port {
        let kind = if event {
            "MIDI / UMP"
        } else if ja {
            "音声"
        } else {
            "Audio"
        };
        ui.label(format!("{kind} · Bus {bus}"));
    } else if clips.is_some() && node.pins.iter().any(|&(_, event, _)| event) {
        ui.label("MIDI / UMP");
    }
    for detail in &node.details {
        ui.label(detail);
    }
    if let Some(clips) = clips {
        let mut visible = clips
            .iter()
            .filter(|clip| {
                port.is_none_or(|(event, bus)| {
                    // Timeline audio is mixed into track input bus 0.
                    if event {
                        clip.kind == ClipKind::Midi
                    } else {
                        bus == 0 && clip.kind == ClipKind::Audio
                    }
                })
            })
            .peekable();
        if visible.peek().is_none() {
            ui.label(if ja {
                "タイムラインに該当クリップなし"
            } else {
                "No matching timeline clips"
            });
        }
        for clip in visible.by_ref().take(8) {
            let kind = match (&clip.kind, ja) {
                (ClipKind::Midi, true) => "MIDI クリップ (UMP)",
                (ClipKind::Midi, false) => "MIDI clip (UMP)",
                (ClipKind::Audio, true) => "オーディオクリップ",
                (ClipKind::Audio, false) => "Audio clip",
            };
            let mut label = kind.to_owned();
            if !clip.name.is_empty() {
                label.push_str(" · ");
                label.push_str(&clip.name);
            }
            if clip.muted {
                label.push_str(if ja { " (ミュート)" } else { " (muted)" });
            }
            ui.label(label);
        }
        let remaining = visible.count();
        if remaining > 0 {
            ui.label(if ja {
                format!("ほか {remaining} 件")
            } else {
                format!("{remaining} more")
            });
        }
    }
}

pub struct WireHover<'a> {
    pointer: Option<Pos2>,
    nearest: Option<Hit<'a>>,
}

struct Hit<'a> {
    distance_sq: f32,
    id: Id,
    ends: [End<'a>; 2],
    event: bool,
}

impl<'a> WireHover<'a> {
    pub fn new(pointer: Option<Pos2>) -> Self {
        Self {
            pointer,
            nearest: None,
        }
    }

    pub fn consider(&mut self, id: Id, points: &[Pos2], ends: [End<'a>; 2], event: bool) {
        let Some(pointer) = self.pointer else { return };
        let distance_sq = points
            .windows(2)
            .map(|pair| segment_distance_sq(pointer, pair[0], pair[1]))
            .fold(f32::INFINITY, f32::min);
        if distance_sq <= 5.0_f32.powi(2)
            && self
                .nearest
                .as_ref()
                .is_none_or(|hit| distance_sq <= hit.distance_sq)
        {
            self.nearest = Some(Hit {
                distance_sq,
                id,
                ends,
                event,
            });
        }
    }

    pub fn consider_curve(
        &mut self,
        id: Id,
        curve: &egui::epaint::CubicBezierShape,
        ends: [End<'a>; 2],
        event: bool,
    ) {
        if self
            .pointer
            .is_some_and(|pointer| curve.visual_bounding_rect().expand(5.0).contains(pointer))
        {
            self.consider(id, &curve.flatten(Some(0.5)), ends, event);
        }
    }

    pub fn show(self, ui: &Ui, ja: bool) {
        if let (Some(pointer), Some(hit)) = (self.pointer, self.nearest) {
            let rect = Rect::from_center_size(pointer, vec2(2.0, 2.0));
            ui.interact(rect, hit.id, egui::Sense::hover())
                .on_hover_ui_at_pointer(|ui| {
                    ui.horizontal_top(|ui| {
                        for (column, end) in hit.ends.into_iter().enumerate() {
                            ui.vertical(|ui| end.show(ui, column == 0, hit.event, ja));
                        }
                    });
                });
        }
    }
}

fn segment_distance_sq(point: Pos2, from: Pos2, to: Pos2) -> f32 {
    let segment = to - from;
    let length_sq = segment.length_sq();
    if length_sq == 0.0 {
        return point.distance_sq(from);
    }
    let fraction = ((point - from).dot(segment) / length_sq).clamp(0.0, 1.0);
    point.distance_sq(from + segment * fraction)
}
