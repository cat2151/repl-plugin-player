use super::*;

#[test]
fn list_width_tracks_the_widest_filtered_row() {
    let ctx = egui::Context::default();
    let mut panel = SnippetsPanel {
        entries: ["short", "a much wider user snippet"]
            .into_iter()
            .map(|name| Snippet {
                name: name.into(),
                group: "User",
                keywords: String::new(),
                code: "preview();".into(),
            })
            .collect(),
        ..Default::default()
    };
    let (shapes, _) = frame(&ctx, &mut panel, vec![]);
    let (wide_row, wide_list) = text_rect(&shapes, "User · a much wider user snippet");
    let (_, wide_preview) = text_rect(&shapes, "preview();");
    assert!(wide_list.contains_rect(wide_row));
    assert!(wide_preview.left() > wide_row.right());
    assert!(wide_preview.left() < 500.0);

    panel.filter = "short".into();
    let (shapes, _) = frame(&ctx, &mut panel, vec![]);
    let (short_row, short_list) = text_rect(&shapes, "User · short");
    let (_, short_preview) = text_rect(&shapes, "preview();");
    assert!(short_list.contains_rect(short_row));
    assert!(short_preview.left() > short_row.right());
    assert!(
        ((wide_preview.left() - short_preview.left()) - (wide_row.width() - short_row.width()))
            .abs()
            <= 2.0
    );
}

#[test]
fn wrapped_preview_keeps_monospace_spacing() {
    let ctx = egui::Context::default();
    let line = "// aligned text";
    let code = format!("{line} {}\n{line}", "more words ".repeat(20));
    let mut panel = SnippetsPanel {
        entries: vec![Snippet {
            name: "spacing-example".into(),
            group: "User",
            keywords: String::new(),
            code: code.clone(),
        }],
        ..Default::default()
    };
    let (shapes, _) = frame(&ctx, &mut panel, vec![]);
    let galley = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == code => Some(&text.galley),
            _ => None,
        })
        .expect("preview code");
    assert!(galley.rows.len() > 2, "the long line must wrap");
    let wrapped = &galley.rows[0].glyphs[..line.len()];
    let short = &galley.rows.last().unwrap().glyphs;
    for (a, b) in wrapped.iter().zip(short) {
        assert_eq!(a.chr, b.chr);
        assert_eq!(a.pos.x, b.pos.x, "glyph {} shifted across rows", a.chr);
    }
}
