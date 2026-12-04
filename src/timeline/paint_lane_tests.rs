use super::*;

/// The audio clip blocks the last frame drew.
fn blocks(view: &View) -> Vec<Rect> {
    let ctx = egui::Context::default();
    let output = render_timeline(&ctx, view, 80.0);
    let mut blocks = Vec::new();
    for clipped in &output.shapes {
        rectangles(
            &clipped.shape,
            AUDIO_COLOR.gamma_multiply(0.25),
            &mut blocks,
        );
    }
    output.drop_without_applying_deltas();
    blocks
}

#[test]
fn audio_clips_at_the_same_place_are_drawn_one_above_the_other() {
    let mut view = fixture();
    let clip = || audio_clip(std::path::Path::new(""));
    view.tracks[0].clips = vec![clip(), clip()];
    let stacked = blocks(&view);
    let [upper, lower] = stacked[..] else {
        panic!("expected two clip blocks: {stacked:?}");
    };
    assert_eq!(upper.x_range(), lower.x_range());
    assert!(
        upper.bottom() <= lower.top(),
        "{upper:?} overlaps {lower:?}"
    );

    view.tracks[0].clips.pop();
    let [alone] = blocks(&view)[..] else {
        panic!("expected one clip block");
    };
    assert_eq!(alone.top(), upper.top());
    assert_eq!(alone.bottom(), lower.bottom());
}
