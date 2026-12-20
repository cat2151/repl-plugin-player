use super::{Graph, frame};
use eframe::egui::{self, Event, PointerButton, Pos2, Shape};
use repl_extension_api::signal_graph::PreviewTarget;

pub(super) fn check(
    ctx: &egui::Context,
    graph: &Graph,
    shapes: &[Shape],
    draw: &mut impl FnMut(&mut egui::Ui),
) {
    let centers = |label: &str| {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let gains = centers("Track Volume");
    let solo = centers("s");
    let mute = centers("m");
    assert_eq!(solo.len(), gains.len());
    assert_eq!(mute.len(), gains.len());
    for ((gain, solo), mute) in gains.iter().zip(&solo).zip(&mute) {
        assert!(solo.x < gain.x && solo.y < gain.y);
        assert!(mute.x < gain.x && mute.y > gain.y);
    }
    let [patch] = centers("p").try_into().expect("one patch button");
    let [effect] = centers("e").try_into().expect("one effect button");
    let [bypass] = centers("b").try_into().expect("one bypass button");
    let [diff] = centers("d").try_into().expect("one comparison button");
    let mut plugin_ui = centers("u");
    plugin_ui.sort_by(|a, b| a.x.total_cmp(&b.x));
    let [synth_ui, effect_ui] = plugin_ui.try_into().expect("two plugin UI buttons");
    let synth = centers("Source")[0];
    let branch = centers("Branch A")[0];
    assert!(patch.x < synth.x && patch.y < synth.y);
    assert!(effect.x < branch.x && effect.y < branch.y);
    assert!(bypass.x < branch.x && bypass.y > branch.y);
    assert!(synth_ui.x > synth.x && synth_ui.y > synth.y);
    assert!(effect_ui.x > branch.x && effect_ui.y > branch.y);

    // The previous tooltip still owns this egui layer when the pointer moves to d.
    frame(ctx, 2.5, vec![Event::PointerMoved(bypass)], &mut *draw);
    let shown = frame(ctx, 2.6, vec![], &mut *draw);
    assert!(shown.iter().any(|shape| matches!(shape, Shape::Text(text)
        if text.galley.text() == "バイパス")));
    frame(ctx, 2.7, vec![Event::PointerMoved(diff)], &mut *draw);
    assert!(matches!(
        graph.preview_request.take(),
        Some(PreviewTarget::EffectComparison(43))
    ));
    let shown = frame(ctx, 2.8, vec![Event::PointerMoved(effect_ui)], &mut *draw);
    assert!(graph.preview_request.take().is_none());
    let shown = shown.into_iter().chain(frame(ctx, 2.9, vec![], &mut *draw));
    assert!(
        shown
            .into_iter()
            .any(|shape| matches!(shape, Shape::Text(text)
        if text.galley.text() == "UI を表示"))
    );

    let mut time = 3.0;
    let mut click = |pos: Pos2| {
        for pressed in [true, false] {
            time += 0.1;
            frame(
                ctx,
                time,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut *draw,
            );
        }
    };
    click(solo[1]);
    assert_eq!(graph.clicked_track_input.take(), Some(1));
    assert_eq!(graph.clicked_track_volume.take(), None);
    click(mute[0]);
    assert_eq!(graph.clicked_track_volume.take(), Some(0));
    assert_eq!(graph.clicked_track_input.take(), None);
    click(patch);
    assert_eq!(graph.clicked_plugin.take(), Some(42));
    click(effect);
    assert_eq!(graph.clicked_plugin.take(), Some(43));
    assert_eq!(graph.clicked_effect_bypass.take(), None);
    click(bypass);
    assert_eq!(graph.clicked_effect_bypass.take(), Some(43));
    assert_eq!(graph.clicked_plugin.take(), None);
    click(diff);
    assert_eq!(graph.clicked_effect_diff.take(), Some(43));
    assert_eq!(graph.clicked_plugin.take(), None);
    assert_eq!(graph.clicked_effect_bypass.take(), None);
    for (pos, instance) in [(synth_ui, 42), (effect_ui, 43)] {
        click(pos);
        assert_eq!(graph.clicked_plugin_ui.take(), Some(instance));
        assert_eq!(graph.clicked_plugin.take(), None);
        assert_eq!(graph.clicked_effect_bypass.take(), None);
        assert_eq!(graph.clicked_effect_diff.take(), None);
    }
}
