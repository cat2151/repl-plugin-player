use eframe::egui::{self, pos2, vec2, Color32, Rect, Stroke, Ui};
use egui::emath::TSTransform;
use repl_extension_api::{
    signal_graph::{Clip, Endpoint, TRACK_GAIN},
    Frame,
};

mod activity;
mod backgrounds;
mod controls;
mod layout;
mod observation;
mod tooltip;
mod topology;
mod viewport;
mod wire;

use layout::{Canvas, Lane};
use tooltip::{End, WireHover};
use wire::Wire;

const PULSE_INTENSITY: f32 = 0.1;

#[derive(Clone, Copy)]
struct Colors {
    audio: Color32,
    event: Color32,
    pulse: Color32,
}

struct NodeStyle<'a> {
    track_control: bool,
    border_color: Option<Color32>,
    pulse: f32,
    buttons: &'a [Option<controls::Button<'a>>],
}

impl NodeStyle<'_> {
    fn plain(pulse: f32) -> Self {
        Self {
            track_control: false,
            border_color: None,
            pulse,
            buttons: &[],
        }
    }
}

pub fn show(ui: &mut Ui, frame: &Frame) {
    let Some(graph) = frame.signal_graph else {
        return;
    };
    backgrounds::start(ui.ctx());
    let ja = frame.language == "ja";
    let mut lanes: Vec<_> = graph
        .tracks
        .iter()
        .map(|track| {
            let mut label = format!("Track {}", track.index);
            if !track.name.is_empty() {
                label.push_str(" · ");
                label.push_str(&track.name);
            }
            let id = ui.scope_id().with((
                "track",
                &track.id,
                track.id.is_empty().then_some(track.index),
            ));
            Lane::new(track, label, id, ja)
        })
        .collect();
    observation::add_preview_pins(&mut lanes, graph);
    let mut master = graph.master.as_ref().map(|track| {
        let mut lane = Lane::new(track, "Master".into(), ui.scope_id().with("master"), ja);
        lane.clips = None;
        lane.mix_target = None;
        lane
    });
    let mut canvas = Canvas::place(
        ui.scope_id(),
        &mut lanes,
        master.as_mut(),
        &graph.routes,
        ja,
    );
    if let Some(device) = &graph.device {
        if !device.name.is_empty() {
            canvas.device.details.push(device.name.clone());
        }
        canvas.device.details.push(format!(
            "{} Hz · {} {}",
            device.sample_rate,
            device.channels,
            if ja { "チャンネル" } else { "channels" },
        ));
    }
    ui.scope(|ui| {
        let Some(transform) = viewport::show(ui, canvas.size, ja) else {
            return;
        };
        let scale = transform.scaling;
        let painter = ui.painter().clone();
        let observations = observation::markers(&lanes, graph, transform);
        let mut hover = WireHover::new(ui.ctx().pointer_hover_pos().filter(|&pointer| {
            ui.rect_contains_pointer(ui.clip_rect())
                && !ui.input(|input| input.pointer.any_down())
                && !observations
                    .iter()
                    .any(|marker| marker.rect.contains(pointer))
                && !lanes
                    .iter()
                    .chain(master.iter())
                    .flat_map(|lane| lane.nodes.values())
                    .chain(canvas.mix.iter())
                    .chain([&canvas.device])
                    .any(|node| (transform * node.rect).contains(pointer))
        }));
        let audio = if ui.visuals().dark_mode {
            Color32::from_rgb(101, 207, 226)
        } else {
            Color32::from_rgb(0, 105, 131)
        };
        let event = if ui.visuals().dark_mode {
            Color32::from_rgb(246, 185, 92)
        } else {
            Color32::from_rgb(147, 86, 11)
        };
        let pulse_color = if ui.visuals().dark_mode {
            Color32::from_rgb(230, 180, 255)
        } else {
            Color32::from_rgb(132, 44, 196)
        };
        let colors = Colors {
            audio,
            event,
            pulse: pulse_color,
        };
        let activity = activity::Activity::new(&lanes, master.as_ref(), graph, &canvas);
        let time = ui.input(|input| input.time);
        let wire = |color, strength, progress| {
            Wire::new(color, pulse_color, strength, scale, progress, time)
        };
        for (lane, activity) in lanes.iter().chain(master.iter()).zip(&activity.lanes) {
            let rect = transform * lane.rect;
            painter.rect_filled(rect, 6.0 * scale, ui.visuals().faint_bg_color);
            painter.rect_stroke(
                rect,
                6.0 * scale,
                ui.visuals().widgets.noninteractive.bg_stroke,
                egui::StrokeKind::Inside,
            );
            for (index, (edge, detour)) in lane.edges.iter().zip(&lane.detours).enumerate() {
                let (Some(source), Some(target)) = (
                    End::in_lane(lane, &edge.source.node, edge.source.bus),
                    End::in_lane(lane, &edge.target.node, edge.target.bus),
                ) else {
                    continue;
                };
                let ends = [source, target];
                let id = lane.nodes[&Endpoint::Input].id.with(("edge", index));
                let Some(from) = lane.pin(&edge.source.node, true, edge.event, edge.source.bus)
                else {
                    continue;
                };
                let Some(to) = lane.pin(&edge.target.node, false, edge.event, edge.target.bus)
                else {
                    continue;
                };
                let color = if edge.event { event } else { audio };
                let progress = lane.activity.events.get(edge).map(|pulse| pulse.progress);
                let wire = wire(color, activity.edges[index], progress);
                if let Some(y) = *detour {
                    let left = from.x + 12.0;
                    let right = to.x - 12.0;
                    let points = [
                        from,
                        pos2(left, from.y),
                        pos2(left, y),
                        pos2(right, y),
                        pos2(right, to.y),
                        to,
                    ];
                    let points = points.map(|point| transform * point);
                    wire.path(&painter, &points);
                    hover.consider(id, &points, ends, edge.event);
                    continue;
                }
                let dx = ((to.x - from.x) * 0.4).max(14.0);
                let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                    [from, from + vec2(dx, 0.0), to - vec2(dx, 0.0), to].map(|p| transform * p),
                    false,
                    Color32::TRANSPARENT,
                    wire.stroke,
                );
                hover.consider_curve(id, &curve, ends, edge.event);
                wire.curve(&painter, curve);
            }
        }
        for (i, route) in graph.routes.iter().enumerate() {
            let Some(lane) = lanes.iter().find(|lane| lane.index == route.track) else {
                continue;
            };
            let from = lane.pin(&Endpoint::Output, true, false, route.source);
            let (to, target) = if route.master {
                let Some(master) = master.as_ref() else {
                    continue;
                };
                (
                    master.pin(&Endpoint::Input, false, false, route.target),
                    End::in_lane(master, &Endpoint::Input, route.target),
                )
            } else {
                let Some(mix) = canvas.mix.as_ref() else {
                    continue;
                };
                (
                    mix.pin(false, false, route.target),
                    Some(End::new(mix, route.target)),
                )
            };
            let source = End::in_lane(lane, &Endpoint::Output, route.source);
            if let (Some(from), Some(to), Some(source), Some(target)) = (from, to, source, target) {
                let x = canvas.route_x(i);
                let points =
                    [from, pos2(x, from.y), pos2(x, to.y), to].map(|point| transform * point);
                wire(audio, activity.routes[i], None).path(&painter, &points);
                hover.consider(
                    ui.scope_id().with(("route", i)),
                    &points,
                    [source, target],
                    false,
                );
            }
        }
        for (edge, pulse) in canvas.device_edges.iter().zip(&activity.device_edges) {
            let (from, to) = (edge.from, edge.to);
            let points = [from, pos2(to.x - 18.0, from.y), pos2(to.x - 18.0, to.y), to]
                .map(|point| transform * point);
            wire(audio, *pulse, None).path(&painter, &points);
            let bus = edge.source_bus;
            let source = if let Some(master) = &master {
                End::in_lane(master, &Endpoint::Output, bus)
            } else {
                canvas.mix.as_ref().map(|mix| End::new(mix, bus))
            };
            if let Some(source) = source {
                hover.consider(
                    canvas.device.id.with(bus),
                    &points,
                    [source, End::new(&canvas.device, 0)],
                    false,
                );
            }
        }
        let gain = topology::node(TRACK_GAIN);
        for (lane, activity) in lanes.iter().chain(master.iter()).zip(&activity.lanes) {
            painter.text(
                transform * (lane.rect.min + vec2(9.0, 13.0)),
                egui::Align2::LEFT_CENTER,
                &lane.label,
                egui::FontId::proportional(13.0 * scale),
                ui.visuals().text_color(),
            );
            for (endpoint, node) in &lane.nodes {
                let clips = if *endpoint == Endpoint::Input {
                    lane.clips
                } else {
                    None
                };
                let mute_target = lane.mix_target.filter(|_| *endpoint == gain);
                let solo_target = lane.mix_target.filter(|_| *endpoint == Endpoint::Input);
                let buttons = controls::for_node(graph, lane, node, mute_target, ja);
                let border = mute_target
                    .filter(|_| lane.muted)
                    .map(|_| ui.visuals().warn_fg_color)
                    .or_else(|| {
                        solo_target
                            .filter(|_| lane.solo)
                            .map(|_| ui.visuals().selection.stroke.color)
                    });
                let Some(response) = paint_node(
                    ui,
                    node,
                    transform,
                    colors,
                    clips,
                    ja,
                    NodeStyle {
                        track_control: mute_target.is_some() || solo_target.is_some(),
                        border_color: border,
                        pulse: activity.node(endpoint),
                        buttons: &buttons,
                    },
                ) else {
                    continue;
                };
                if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(track) = mute_target {
                        graph.clicked_track_volume.set(Some(track));
                    } else if let Some(track) = solo_target {
                        graph.clicked_track_input.set(Some(track));
                    } else if let Some(instance) = node.plugin_instance {
                        graph.clicked_plugin.set(Some(instance));
                    }
                }
                if response.secondary_clicked() {
                    if let Some(instance) = node.effect_instance {
                        graph.clicked_effect_bypass.set(Some(instance));
                    }
                }
            }
        }
        if let Some(mix) = &canvas.mix {
            paint_node(
                ui,
                mix,
                transform,
                colors,
                None,
                ja,
                NodeStyle::plain(activity.mix),
            );
        }
        paint_node(
            ui,
            &canvas.device,
            transform,
            colors,
            None,
            ja,
            NodeStyle::plain(activity.device),
        );
        for marker in observations {
            marker.show(ui, graph, audio, event, scale);
        }
        hover.show(ui, ja);
    });
}

fn paint_node(
    ui: &Ui,
    node: &layout::Node,
    transform: TSTransform,
    colors: Colors,
    clips: Option<&[Clip]>,
    ja: bool,
    NodeStyle {
        track_control,
        border_color,
        pulse,
        buttons,
    }: NodeStyle<'_>,
) -> Option<egui::Response> {
    let rect = transform * node.rect;
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let scale = transform.scaling;
    let pulse = pulse * PULSE_INTENSITY;
    let painter = ui.painter();
    let visuals = &ui.visuals().widgets.inactive;
    let background = if node.bypassed {
        ui.visuals().faint_bg_color
    } else {
        visuals.bg_fill
    };
    painter.rect_filled(
        rect,
        4.0 * scale,
        background.lerp_to_gamma(colors.pulse, 0.35 * pulse),
    );
    let image = backgrounds::paint(ui, node, rect.shrink(4.0 * scale));
    let border = border_color.map_or(visuals.bg_stroke, |color| {
        Stroke::new((2.0 * scale).max(1.0), color)
    });
    painter.rect_stroke(rect, 4.0 * scale, border, egui::StrokeKind::Inside);
    if pulse > 0.0 {
        painter.rect_stroke(
            rect,
            4.0 * scale,
            Stroke::new((2.5 * scale).max(1.3), colors.pulse.gamma_multiply(pulse)),
            egui::StrokeKind::Outside,
        );
    }
    let text_color = visuals.text_color();
    let font = egui::FontId::proportional(13.0 * scale);
    let mut label_rect = rect;
    if buttons.iter().any(Option::is_some) {
        label_rect.min.x += controls::LABEL_INSET * scale;
    }
    if node.plugin_instance.is_some() {
        label_rect.max.x -= controls::LABEL_INSET * scale;
    }
    let galley = painter.layout(
        node.label.clone(),
        font,
        text_color,
        label_rect.width() - 18.0 * scale,
    );
    let text_painter = painter.with_clip_rect(label_rect.shrink(5.0 * scale));
    let text_rect = Rect::from_center_size(label_rect.center(), galley.size());
    if image {
        text_painter.rect_filled(
            text_rect.expand(2.0 * scale),
            2.0 * scale,
            background.gamma_multiply(0.92),
        );
    }
    text_painter.galley(text_rect.min, galley, text_color);
    let mut port_hovered = false;
    for &(output, midi, bus) in &node.pins {
        let Some(position) = node.pin(output, midi, bus) else {
            continue;
        };
        let position = transform * position;
        painter.circle_filled(
            position,
            (3.2 * scale).max(1.0),
            if midi { colors.event } else { colors.audio },
        );
        let pin = Rect::from_center_size(position, vec2(10.0, 10.0) * scale);
        if !port_hovered && ui.rect_contains_pointer(pin) {
            port_hovered = true;
            ui.interact(pin, node.id.with((output, midi, bus)), egui::Sense::hover())
                .on_hover_ui(|ui| tooltip::node_details(ui, node, clips, Some((midi, bus)), ja));
        }
    }
    let clickable = track_control || node.plugin_instance.is_some();
    let sense = if clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let mut response = ui.interact(rect, node.id, sense);
    for button in buttons.iter().flatten() {
        button.show(ui, node, transform);
    }
    if !port_hovered {
        response = response.on_hover_ui(|ui| tooltip::node_details(ui, node, clips, None, ja));
    }
    if clickable {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    clickable.then_some(response)
}
