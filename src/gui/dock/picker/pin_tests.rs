use super::*;

#[test]
fn pin_buttons_reorder_multiple_entries_and_preserve_the_preview_on_reopen() {
    let directory = directory("pins");
    let path = directory.join("layout-auto.toml");
    fs::write(&path, ORIGINAL).unwrap();
    let (mut source, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    let history = source.history_directory();
    fs::create_dir_all(&history).unwrap();
    let archive = |day| history.join(format!("2026-05-0{day}_17-32-00_001.toml"));
    let old_text = "name = 'Old'\n# layout comment\n[root]\nview = 'editor'\n";
    fs::write(archive(1), old_text).unwrap();
    fs::write(
        archive(2),
        format!(
            "name = 'Preview'\n{}",
            ORIGINAL.replace("x = 110", "x = 140")
        ),
    )
    .unwrap();
    fs::write(archive(3), format!("name = 'Recent'\n{ORIGINAL}")).unwrap();

    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut picker = Picker::default();
    picker.open(&layout, Some(&source), None).unwrap();
    for _ in 0..3 {
        key(&ctx, &mut picker, &mut layout, &mut source, Key::ArrowDown);
    }
    assert_eq!(layout.main.position, Some([140.0, 90.0]));

    let click_pin = |picker: &mut Picker,
                     layout: &mut Layout,
                     source: &mut persist::LayoutFile,
                     index: usize| {
        fn find(shape: &egui::Shape, icons: &mut Vec<egui::Pos2>) {
            match shape {
                egui::Shape::Path(path) if path.closed && path.points.len() == 8 => {
                    icons.push(path.points[0] + egui::vec2(4.0, 5.0));
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| find(shape, icons)),
                _ => {}
            }
        }
        let output = ctx.run_ui(RawInput::default(), |ui| {
            picker.show(ui.ctx(), layout, source);
        });
        let mut icons = Vec::new();
        for shape in &output.shapes {
            find(&shape.shape, &mut icons);
        }
        output.drop_without_applying_deltas();
        icons.sort_by(|a, b| a.y.total_cmp(&b.y));
        let pos = icons[index];
        frame(&ctx, picker, layout, source, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                &ctx,
                picker,
                layout,
                source,
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };
    let order = |picker: &Picker| {
        picker
            .0
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .map(|entry| (entry.name().unwrap().to_owned(), entry.pinned()))
            .collect::<Vec<_>>()
    };
    let expected =
        |entries: [(&str, bool); 3]| entries.map(|(name, pinned)| (name.to_owned(), pinned));
    click_pin(&mut picker, &mut layout, &mut source, 2);
    click_pin(&mut picker, &mut layout, &mut source, 2);
    let pinned = expected([("Preview", true), ("Old", true), ("Recent", false)]);
    assert_eq!(order(&picker), pinned);
    assert_eq!(picker.0.as_ref().unwrap().selected_name(), Some("Preview"));
    assert_eq!(layout.main.position, Some([140.0, 90.0]));
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert_eq!(
        fs::read_to_string(archive(1)).unwrap(),
        format!("pinned = true\n{old_text}")
    );

    picker.cancel(&mut layout);
    let (mut source, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    picker.open(&layout, Some(&source), None).unwrap();
    assert_eq!(order(&picker), pinned);
    click_pin(&mut picker, &mut layout, &mut source, 0);
    assert_eq!(
        order(&picker),
        expected([("Old", true), ("Recent", false), ("Preview", false)])
    );
    fs::remove_dir_all(directory).unwrap();
}
