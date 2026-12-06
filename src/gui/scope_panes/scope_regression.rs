use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, Event, PointerButton, Shape};
use std::time::{Duration, Instant};

const NAME: &str = "builtin/scope";
#[path = "../../../patches/uapmd/node-scope/regression.rs"]
mod delay;
pub(crate) use delay::run as run_delay;

pub(super) fn check_effect_spectrum(
    app: Control,
    pair: crate::graph_scopes::Pair,
) -> (Control, Result<(), String>) {
    let enabled = [crate::extension::SIGNAL_GRAPH.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness
        .ctx
        .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    harness.editor.control = Some(app);
    let result = (|| {
        harness.editor.layout = file::read("[root]\nview = 'builtin/signal-graph'", &enabled)?;
        harness.editor.refresh_timeline();
        harness.settle(DEFAULT);
        let master = pair.0[0].track_id.is_empty();
        let button = harness
            .text_rects("d")
            .into_iter()
            .max_by(|a, b| {
                let order = a.center().x.total_cmp(&b.center().x);
                if master {
                    order
                } else {
                    order.reverse()
                }
            })
            .ok_or("No comparison button in Signal Flow")?;
        harness.frame(DEFAULT, vec![Event::PointerMoved(button.center())]);
        wait_for_effect_spectra(&mut harness, &pair, true)?;
        if harness.editor.layout.extension_instances().len() != 1 {
            return Err("Hovering d changed the layout".into());
        }
        harness.frame(DEFAULT, vec![Event::PointerGone]);
        harness.settle(DEFAULT);
        if harness.text("dBFS").is_some()
            || harness.text("dB").is_some()
            || harness.text("Lissajous Overlay").is_some()
            || harness.text("リサジューオーバーレイ").is_some()
            || harness.text("Gain Delta").is_some()
            || harness.editor.scope_panes.signal_graph_preview.is_some()
            || harness
                .editor
                .control
                .as_mut()
                .and_then(Control::graph_scopes)
                .and_then(|scopes| scopes.comparison(&pair))
                .is_some()
        {
            return Err("Leaving d kept the tooltip or its comparison active".into());
        }
        harness.click(button.center(), PointerButton::Primary);
        let panes = harness.editor.layout.extension_instances();
        for view in crate::extension::EFFECT_COMPARISONS {
            if !panes.contains(&(view, Some(crate::extension::EFFECT_DIFF_INSTANCE))) {
                return Err(format!("Missing {view} after clicking d"));
            }
        }
        harness.settle(DEFAULT);
        let window = harness
            .editor
            .layout
            .floating
            .iter()
            .find(|window| window.panes().iter().any(Pane::is_effect_diff))
            .ok_or("No floating comparison window")?;
        let panels = crate::extension::EFFECT_COMPARISONS.map(|view| {
            let pane = Pane::ExtensionInstance {
                name: view.into(),
                id: crate::extension::EFFECT_DIFF_INSTANCE.into(),
            };
            window
                .tree
                .tiles
                .find_pane(&pane)
                .and_then(|tile| window.tree.tiles.rect(tile))
        });
        if !in_two_rows(panels) {
            return Err(format!(
                "The comparison panes are not in a 2×2 layout: {panels:?}"
            ));
        }
        wait_for_effect_spectra(&mut harness, &pair, false)
    })();
    (harness.editor.control.take().unwrap(), result)
}

fn in_two_rows(rects: [Option<egui::Rect>; 4]) -> bool {
    let [Some(tl), Some(tr), Some(bl), Some(br)] = rects else {
        return false;
    };
    let aligned = |a: f32, b: f32| (a - b).abs() <= 1.0;
    aligned(tl.top(), tr.top())
        && aligned(bl.top(), br.top())
        && aligned(tl.left(), bl.left())
        && aligned(tr.left(), br.left())
        && tl.right() <= tr.left()
        && bl.right() <= br.left()
        && tl.bottom() <= bl.top()
        && tr.bottom() <= br.top()
}

fn wait_for_effect_spectra(
    harness: &mut Harness,
    pair: &crate::graph_scopes::Pair,
    tooltip: bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.frame(DEFAULT, vec![]);
        let frame = if tooltip {
            let graph = harness.editor.signal_graph.as_ref().unwrap();
            let labels = crate::extension::EFFECT_COMPARISONS
                .map(|view| harness.text(crate::extension::title(view)));
            graph
                .effect_preview
                .as_ref()
                .filter(|_| in_two_rows(labels))
                .map(|(_, frame)| frame.clone())
        } else {
            let app = harness.editor.control.as_mut().unwrap();
            app.graph_scopes()
                .and_then(|scopes| scopes.comparison(pair))
        };
        if let Some(frame) = frame
            .as_deref()
            .filter(|frame| {
                frame
                    .gain
                    .iter()
                    .any(|&[pre, post]| pre > -60.0 && post > -60.0)
                    && frame.lissajous.iter().all(|trace| {
                        trace
                            .samples
                            .iter()
                            .flatten()
                            .any(|sample| sample.abs() > 0.001)
                    })
            })
            .and_then(|frame| frame.spectra.as_ref())
        {
            let audible = |bin: &[f32; 2]| bin[0].max(bin[1]) > -55.0;
            if frame.pre.bins.iter().any(audible)
                && frame.post.bins.iter().any(audible)
                && frame
                    .pre
                    .bins
                    .iter()
                    .zip(&frame.post.bins)
                    .any(|(pre, post)| (pre[0].max(pre[1]) - post[0].max(post[1])).abs() > 2.0)
            {
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            let view = if tooltip { "tooltip" } else { "panes" };
            return Err(format!(
                "The comparison {view} did not show live effect levels and distinct spectra"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/scope", instance = "left" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "scope" }, { view = "console" }, { view = "reference" },
  ] },
]
"#;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let status = std::env::temp_dir().join(format!("rpp-scope-panes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&status);
    let status = status.join("status.json");
    harness.editor.open_pane_inputs(Some(status.clone()));
    let result = file::read(LAYOUT, &enabled).and_then(|layout| {
        harness.editor.layout = layout;
        check(&mut harness, script)?;
        restart(&mut harness, script, &status)
    });
    let _ = std::fs::remove_dir_all(status.parent().unwrap());
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let left = Pane::ExtensionInstance {
        name: NAME.into(),
        id: "left".into(),
    };
    let right = Pane::ExtensionInstance {
        name: NAME.into(),
        id: "right".into(),
    };
    for _ in 0..2 {
        harness
            .editor
            .control
            .as_mut()
            .unwrap()
            .run(script.cell("open second pane")?)?;
        harness.settle(DEFAULT);
    }
    if !harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("The two scope instances are absent from the dock".into());
    }
    let tiles = &harness.editor.layout.tree.tiles;
    let copies = (tiles.iter())
        .filter(|(_, tile)| matches!(tile, egui_tiles::Tile::Pane(pane) if *pane == right));
    if copies.count() != 1 {
        return Err("Reopening a named scope duplicated its pane".into());
    }
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("prepare tracks")?)?;
    harness.editor.refresh_timeline();
    if !harness.editor.timeline_error.is_empty() {
        return Err(harness.editor.timeline_error.clone());
    }
    harness.settle(DEFAULT);
    choose(harness, false, "Select input", "Track 0")?;
    choose(harness, true, "Select input", "Track 1")?;
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("play both tracks")?)?;
    // A pane chosen in its list follows its track's notes: four cycles of each pitch,
    // so the curve of note 45 has eight times the samples of note 81's.
    let initial = wait_for_curves(harness, Some(8.0))?;

    choose(harness, false, "Track 0", "Track 1")?;
    let changed = wait_for_curves(harness, Some(1.0))?;

    choose(harness, false, "Track 1", "—")?;
    let cleared = wait_for_curves(harness, None)?;

    // The tabs name the inputs; the pane's instance id is not shown.
    choose(harness, false, "Select input", NODE_OUTPUT)?;
    harness.settle(DEFAULT);
    for title in [
        format!("Oscilloscope · {NODE_OUTPUT}"),
        "Oscilloscope · Track 1".into(),
    ] {
        if harness.text(&title).is_none() {
            return Err(format!(
                "The tab {title:?} is not drawn: {:?}",
                titles(harness)
            ));
        }
    }

    harness.float(&left)?;
    if harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("Floating one scope moved the other scope".into());
    }
    harness.dock()?;
    if !harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("The floated scope did not return to the tree".into());
    }
    harness.editor.control.as_mut().unwrap().log.event(
        "scope_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": changed, "after_clear": cleared}),
    )
}

const NODE_OUTPUT: &str = "Track 0 · Surge XT · Output 0";

/// A new editor given only the saved `status`, as after a restart, takes each pane's
/// input back from its place once the instruments are new plugins with new IDs.
fn restart(harness: &mut Harness, script: &Script, status: &std::path::Path) -> Result<(), String> {
    let mut next = Harness::with_extensions(&[NAME.to_owned()]);
    next.editor.control = harness.editor.control.take();
    let result = file::read(LAYOUT, &[NAME.to_owned()]).and_then(|layout| {
        next.editor.layout = layout;
        next.editor.open_pane_inputs(Some(status.to_owned()));
        next.editor.refresh_timeline();
        let before = plugin_ids(&next);
        let control = next.editor.control.as_mut().unwrap();
        control.run(script.cell("open second pane")?)?;
        control.run(script.cell("replace instruments")?)?;
        next.editor.refresh_timeline();
        next.settle(DEFAULT);
        let after = plugin_ids(&next);
        if after.is_empty() || after.iter().any(|id| before.contains(id)) {
            return Err(format!(
                "The instruments kept their IDs: {before:?} → {after:?}"
            ));
        }
        let control = next.editor.control.as_mut().unwrap();
        control.run(script.cell("play both tracks")?)?;
        let lengths = wait_for_curves(&mut next, Some(8.0))?;
        for title in [
            format!("Oscilloscope · {NODE_OUTPUT}"),
            "Oscilloscope · Track 1".into(),
        ] {
            if next.text(&title).is_none() {
                return Err(format!(
                    "After the restart, the tab {title:?} is not drawn: {:?}",
                    titles(&next)
                ));
            }
        }
        next.editor.control.as_mut().unwrap().log.event(
            "scope_panes_restart_verified",
            serde_json::json!({"before": before, "after": after, "lengths": lengths}),
        )
    });
    harness.editor.control = next.editor.control.take();
    result
}

/// The node IDs of the plugins in the last timeline read.
fn plugin_ids(harness: &Harness) -> Vec<String> {
    let timeline = harness.editor.timeline.as_ref();
    let tracks = timeline.and_then(|timeline| timeline.light["tracks"].as_array());
    (tracks.into_iter().flatten())
        .flat_map(|track| track["nodes"].as_array().into_iter().flatten())
        .filter(|node| node["isPlugin"] == true)
        .filter_map(|node| node["nodeId"].as_str().map(str::to_owned))
        .collect()
}

fn choose(harness: &mut Harness, right: bool, from: &str, to: &str) -> Result<(), String> {
    for text in [from, to] {
        let rect = harness
            .text_rects(text)
            .into_iter()
            .find(|rect| (rect.center().x > DEFAULT.x / 2.0) == right)
            .ok_or_else(|| {
                format!(
                    "{text:?} is not drawn in the {} scope",
                    if right { "right" } else { "left" }
                )
            })?;
        harness.click(rect.center(), PointerButton::Primary);
    }
    Ok(())
}

/// Waits until each pane draws one curve, the left one `left` times as long as the right
/// one, or none on the left for `None`. Returns the curves' lengths in samples.
fn wait_for_curves(harness: &mut Harness, left: Option<f64>) -> Result<[usize; 2], String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        let mut lengths = [0; 2];
        for clipped in harness.shapes() {
            let Shape::Path(path) = &clipped.shape else {
                continue;
            };
            if path.stroke.color != egui::epaint::ColorMode::Solid(egui::Color32::LIGHT_GREEN)
                || path.points.len() < 100
            {
                continue;
            }
            // The phase correction shifts a curve; its pane's clip says where it is drawn.
            let side = usize::from(clipped.clip_rect.center().x > DEFAULT.x / 2.0);
            lengths[side] = path.points.len();
        }
        let [drawn_left, right] = lengths;
        let matches = right > 0
            && left.map_or(drawn_left == 0, |ratio| {
                (drawn_left as f64 / right as f64 - ratio).abs() < ratio * 0.01
            });
        if matches {
            return Ok(lengths);
        }
        if Instant::now() >= deadline {
            return Err(format!("Unexpected scope curve lengths {lengths:?}, expected the left one {left:?} times the right one"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// The drawn texts that start with the scope's title.
fn titles(harness: &Harness) -> Vec<String> {
    fn find(shape: &Shape, found: &mut Vec<String>) {
        match shape {
            Shape::Text(text) if text.galley.text().starts_with("Oscilloscope") => {
                found.push(text.galley.text().to_owned())
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, &mut found);
    }
    found
}
