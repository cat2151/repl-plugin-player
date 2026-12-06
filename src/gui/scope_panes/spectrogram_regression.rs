//! A `builtin/spectrogram` pane on a live instrument output: with the guide turned on from
//! the ☰ menu, the guide line is drawn at the track's one pitch, and the newest column is
//! loudest on that line.
use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, epaint::ImageData, Color32, Rect, Shape};
use std::time::{Duration, Instant};

const NAME: &str = "builtin/spectrogram";
const GUIDE: Color32 = Color32::from_rgba_premultiplied(150, 150, 150, 150);
const BACKGROUND: Color32 = Color32::from_rgb(14, 16, 24);

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/spectrogram", instance = "live" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "console" },
  ] },
]
"#;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = file::read(LAYOUT, &enabled).and_then(|layout| {
        harness.editor.layout = layout;
        check(&mut harness, script)
    });
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    for cell in ["prepare track", "open pane"] {
        let control = harness.editor.control.as_mut().unwrap();
        control.run(script.cell(cell)?)?;
    }
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    harness.click_text("☰", egui::PointerButton::Primary)?;
    let guide = if crate::i18n::language() == "ja" {
        "水平ガイド"
    } else {
        "Horizontal guide"
    };
    harness.click_text(guide, egui::PointerButton::Primary)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        match loudest_on_guide(harness) {
            Ok(found) => {
                return harness.editor.control.as_mut().unwrap().log.event(
                    "spectrogram_panes_verified",
                    serde_json::json!({"guide_y": found.0, "loudest_y": found.1}),
                );
            }
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => {}
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// The guide line's y and the y of the loudest row in the newest drawn column.
fn loudest_on_guide(harness: &Harness) -> Result<(f32, f32), String> {
    let mut guides = vec![];
    let mut plot = None;
    for clipped in harness.shapes() {
        collect(&clipped.shape, &mut guides, &mut plot);
    }
    let [guide] = guides[..] else {
        return Err(format!("Guide lines at {guides:?}, expected one"));
    };
    let plot = plot.ok_or("The spectrogram image is not drawn")?;
    let image = harness
        .images
        .iter()
        .find_map(|delta| match &delta.image {
            ImageData::Color(image) if image.height() == plot.height().round() as usize => {
                Some(image)
            }
            _ => None,
        })
        .ok_or("No spectrogram image was uploaded")?;
    let [width, rows] = image.resolution();
    let column = (0..width)
        .rev()
        .find(|&x| (0..rows).any(|y| image.pixels()[y * width + x] != BACKGROUND))
        .ok_or("Every column is silent")?;
    let loudness = |y: usize| {
        let pixel = image.pixels()[y * width + column];
        u16::from(pixel.r()) + u16::from(pixel.g()) + u16::from(pixel.b())
    };
    let row = (0..rows).max_by_key(|&y| loudness(y)).unwrap();
    let loudest = plot.top() + (row as f32 + 0.5) * plot.height() / rows as f32;
    // One semitone is about 2.5 px at this height; allow a semitone either way.
    if (loudest - guide).abs() > 3.0 {
        return Err(format!("Loudest at y {loudest}, guide at y {guide}"));
    }
    Ok((guide, loudest))
}

fn collect(shape: &Shape, guides: &mut Vec<f32>, plot: &mut Option<Rect>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, guides, plot)),
        Shape::LineSegment { points, stroke } if stroke.color == GUIDE => guides.push(points[0].y),
        Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
            *plot = Some(mesh.calc_bounds());
        }
        _ => {}
    }
}
