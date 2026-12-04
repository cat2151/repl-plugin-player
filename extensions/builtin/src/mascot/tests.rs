use super::*;

#[test]
fn portrait_matches_the_displayed_psd_and_crops_the_top_thirty_percent() {
    let ctx = egui::Context::default();
    let texture = ctx.load_texture(
        "portrait",
        egui::ColorImage::filled([100, 200], Color32::BLUE),
        egui::TextureOptions::LINEAR,
    );
    let portrait = Portrait {
        frame: Arc::new(Frame {
            writer_pid: 1,
            captured_at_unix_ms: 0,
            png_path: "X:/cache/pose.png".into(),
            psd_path_in_zip: "素材/四国めたん立ち絵.psd".into(),
            view_rect: [0.0, 0.0, 100.0, 200.0],
            image_rect: [0.0, 0.0, 100.0, 200.0],
            portrait_uv: [0.0, 0.0, 1.0, 0.30],
            bend_offset_x: None,
        }),
        texture,
    };
    assert!(portrait.matches("四国めたん"));
    assert!(!portrait.matches("ずんだもん"));
    let bounds = Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(124.0, 42.0));
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        portrait.paint_crop(ui, bounds)
    });
    let mesh = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == portrait.texture.id() => Some(mesh),
            _ => None,
        })
        .unwrap();
    assert!(mesh
        .vertices
        .iter()
        .all(|vertex| (0.0..=0.30).contains(&vertex.uv.y)));
    assert!(mesh.vertices.iter().any(|vertex| vertex.uv.y == 0.30));
    let rect = mesh.calc_bounds();
    assert!(bounds.contains_rect(rect));
    assert!((rect.width() / rect.height() - 100.0 / 60.0).abs() < 0.001);
    output.drop_without_applying_deltas();
}
