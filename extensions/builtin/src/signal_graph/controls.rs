use super::{
    layout::{Lane, Node},
    tooltip,
};
use eframe::egui::{self, emath::TSTransform, pos2, vec2, Rect, Ui};
use repl_extension_api::signal_graph::{Graph, PreviewTarget};
use std::cell::Cell;

const SIZE: f32 = 16.0;
const LEFT: f32 = 7.0;
const INSET_Y: f32 = 3.0;
pub(super) const LABEL_INSET: f32 = LEFT + SIZE;

pub(super) struct Button<'a> {
    letter: &'static str,
    name: &'static str,
    bottom: bool,
    right: bool,
    active: bool,
    action: Action<'a>,
}

enum Action<'a> {
    Track(&'a Cell<Option<usize>>, usize),
    Plugin(&'a Cell<Option<i32>>, i32),
    EffectComparison(&'a Graph, i32, bool),
}

pub(super) fn for_node<'a>(
    graph: &'a Graph,
    lane: &Lane<'_>,
    node: &Node,
    gain_track: Option<usize>,
    ja: bool,
) -> [Option<Button<'a>>; 4] {
    if let Some(track) = gain_track {
        return [
            Some(Button {
                letter: "s",
                name: if ja { "ソロ" } else { "Solo" },
                bottom: false,
                right: false,
                active: lane.solo,
                action: Action::Track(&graph.clicked_track_input, track),
            }),
            Some(Button {
                letter: "m",
                name: if ja { "ミュート" } else { "Mute" },
                bottom: true,
                right: false,
                active: lane.muted,
                action: Action::Track(&graph.clicked_track_volume, track),
            }),
            None,
            None,
        ];
    }
    let effect = node.effect_instance.is_some();
    [
        node.plugin_instance.map(|instance| Button {
            letter: if effect { "e" } else { "p" },
            name: match (effect, ja) {
                (true, true) => "エフェクト選択",
                (true, false) => "Effect Select",
                (false, true) => "パッチ選択",
                (false, false) => "Patch Select",
            },
            bottom: false,
            right: false,
            active: false,
            action: Action::Plugin(&graph.clicked_plugin, instance),
        }),
        node.effect_instance.map(|instance| Button {
            letter: "b",
            name: if ja { "バイパス" } else { "Bypass" },
            bottom: true,
            right: false,
            active: node.bypassed,
            action: Action::Plugin(&graph.clicked_effect_bypass, instance),
        }),
        node.effect_instance.map(|instance| Button {
            letter: "d",
            name: if ja {
                "エフェクト前後の比較"
            } else {
                "Effect Comparison"
            },
            bottom: false,
            right: true,
            active: false,
            action: Action::EffectComparison(graph, instance, ja),
        }),
        node.plugin_instance.map(|instance| Button {
            letter: "u",
            name: if ja { "UI を表示" } else { "Show UI" },
            bottom: true,
            right: true,
            active: false,
            action: Action::Plugin(&graph.clicked_plugin_ui, instance),
        }),
    ]
}

impl Button<'_> {
    pub(super) fn show(&self, ui: &Ui, node: &Node, transform: TSTransform) -> bool {
        let top = if self.bottom {
            node.rect.bottom() - INSET_Y - SIZE
        } else {
            node.rect.top() + INSET_Y
        };
        let left = if self.right {
            node.rect.right() - LABEL_INSET
        } else {
            node.rect.left() + LEFT
        };
        let rect = transform * Rect::from_min_size(pos2(left, top), vec2(SIZE, SIZE));
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let response = ui
            .interact(rect, node.id.with(self.letter), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        tooltip::button(&response, |ui| match self.action {
            Action::EffectComparison(graph, instance, ja) => {
                let pair = graph
                    .effect_preview
                    .as_ref()
                    .filter(|(id, _)| *id == instance)
                    .map(|(_, pair)| pair.as_ref());
                crate::audio_comparison::preview(ui, pair, ja);
                graph
                    .preview_request
                    .set(Some(PreviewTarget::EffectComparison(instance)));
            }
            _ => {
                ui.set_max_width(ui.spacing().tooltip_width);
                ui.label(self.name);
            }
        });
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), self.name)
        });
        let visuals = ui.style().interact_selectable(&response, self.active);
        let painter = ui.painter();
        let scale = transform.scaling;
        let border = if visuals.bg_stroke.is_empty() {
            egui::Stroke::new(
                (0.8 * scale).max(0.6),
                visuals.text_color().gamma_multiply(0.5),
            )
        } else {
            visuals.bg_stroke
        };
        painter.rect(
            rect,
            3.0 * scale,
            visuals.weak_bg_fill,
            border,
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            self.letter,
            egui::FontId::proportional(13.0 * scale),
            visuals.text_color(),
        );
        if response.clicked() {
            match self.action {
                Action::Track(clicked, track) => clicked.set(Some(track)),
                Action::Plugin(clicked, instance) => clicked.set(Some(instance)),
                Action::EffectComparison(graph, instance, _) => {
                    graph.clicked_effect_diff.set(Some(instance));
                }
            }
        }
        response.hovered()
    }
}
