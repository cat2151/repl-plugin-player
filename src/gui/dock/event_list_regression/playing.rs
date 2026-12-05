//! The event list's mark on the row the playhead is in, followed by scrolling while a loop
//! plays a track with more rows than the pane shows, and gone once playback stops.
use super::super::harness::{Harness, DEFAULT};
use super::{INSTANCE, NAME};
use crate::e2e_script::Script;
use eframe::egui::{self, epaint::Shape, Color32, Rect};
use std::time::{Duration, Instant};

/// The line left of the playing row, as cat-smf-editor draws it.
const PLAYING: Color32 = Color32::LIGHT_GREEN;
const PLAYING_WIDTH: f32 = 4.0;

/// What the playing check saw: the long track the pane shows, the last row shown before
/// playing, and the row marked once the pane had scrolled past it.
pub(super) struct Followed {
    pub long: String,
    pub shown: usize,
    pub marked: usize,
}

/// `before` is the number of rows of the track shown until now, fewer than the long track's.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    before: usize,
) -> Result<Followed, String> {
    if !marks(harness).is_empty() {
        return Err("A playing mark is drawn while stopped".into());
    }
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("play a long track")?)?;
    let long = control.eval(script.cell("long track")?, "E2E: event list long track")?;
    let long: String = serde_json::from_str(&long).map_err(|e| format!("{long}: {e}"))?;
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    let shown = wait(harness, "the long track's first rows", |harness| {
        let follows = harness.editor.clip_panes.track(&key) == Some(long.as_str());
        let numbers = numbers(harness);
        let first = numbers.iter().any(|(number, _)| *number == 1);
        let last = numbers.iter().map(|(number, _)| *number).max();
        // More rows than before: the long track's rows have replaced the previous ones.
        last.filter(|&last| follows && first && last > before)
    })?;
    let marked = wait(harness, "a playing mark below the first rows", |harness| {
        let rows = numbers(harness);
        marks(harness).into_iter().find_map(|mark| {
            let (number, _) = rows
                .iter()
                .find(|(_, rect)| mark.y_range().contains(rect.center().y))?;
            (*number > shown).then_some(*number)
        })
    })?;
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("stop playing")?)?;
    wait(harness, "no playing mark after stopping", |harness| {
        marks(harness).is_empty().then_some(())
    })?;
    Ok(Followed {
        long,
        shown,
        marked,
    })
}

/// Reads the timeline again and draws a frame every 20 ms until `found` gives a value.
fn wait<T>(
    harness: &mut Harness,
    what: &str,
    mut found: impl FnMut(&Harness) -> Option<T>,
) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        if let Some(value) = found(harness) {
            return Ok(value);
        }
        if Instant::now() >= deadline {
            return Err(format!("Timed out waiting for {what}"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The playing marks drawn inside the visible part of the pane: the 4 wide line left of the
/// playing row, as a rect.
pub(super) fn marks(harness: &Harness) -> Vec<Rect> {
    let mut found = vec![];
    for clipped in harness.shapes() {
        playing(&clipped.shape, clipped.clip_rect, &mut found);
    }
    found
}

/// The rows the playing marks are on: each mark's height across the visible part of the pane.
pub(in crate::gui::dock) fn marked_rows(harness: &Harness) -> Vec<Rect> {
    let mut found = vec![];
    for clipped in harness.shapes() {
        let mut marks = vec![];
        playing(&clipped.shape, clipped.clip_rect, &mut marks);
        let row = |mark: Rect| Rect::from_x_y_ranges(clipped.clip_rect.x_range(), mark.y_range());
        found.extend(marks.into_iter().map(row));
    }
    found
}

fn playing(shape: &Shape, clip: Rect, found: &mut Vec<Rect>) {
    match shape {
        Shape::LineSegment { points, stroke }
            if stroke.color == PLAYING && stroke.width == PLAYING_WIDTH =>
        {
            let half = stroke.width / 2.0;
            let rect = Rect::from_two_pos(points[0], points[1]).expand2(egui::vec2(half, 0.0));
            if points[0].x == points[1].x && clip.contains(rect.center()) {
                found.push(rect);
            }
        }
        Shape::Vec(shapes) => (shapes.iter()).for_each(|shape| playing(shape, clip, found)),
        _ => {}
    }
}

/// The rectangles filled with `color` inside the visible part of the pane.
pub(super) fn painted(harness: &Harness, color: Color32) -> Vec<Rect> {
    let mut found = vec![];
    for clipped in harness.shapes() {
        filled(&clipped.shape, clipped.clip_rect, color, &mut found);
    }
    found
}

fn filled(shape: &Shape, clip: Rect, color: Color32, found: &mut Vec<Rect>) {
    match shape {
        Shape::Rect(rect) if rect.fill == color && clip.contains(rect.rect.center()) => {
            found.push(rect.rect)
        }
        Shape::Vec(shapes) => (shapes.iter()).for_each(|shape| filled(shape, clip, color, found)),
        _ => {}
    }
}

/// The visible numbers of the `Event` column, aligned on the left under the pane's `Event`
/// header and right-aligned by spaces.
pub(super) fn numbers(harness: &Harness) -> Vec<(usize, Rect)> {
    let Some(header) = harness
        .text_rects("Event")
        .into_iter()
        .find(|rect| rect.center().x > DEFAULT.x / 3.0)
    else {
        return vec![];
    };
    let mut found = vec![];
    for clipped in harness.shapes() {
        let Shape::Text(text) = &clipped.shape else {
            continue;
        };
        let rect = Rect::from_min_size(text.pos, text.galley.size());
        let column = (rect.left() - header.left()).abs() < 1.0;
        if let (true, true, Ok(number)) = (
            column,
            clipped.clip_rect.contains(rect.center()),
            text.galley.text().trim().parse::<usize>(),
        ) {
            found.push((number, rect));
        }
    }
    found
}
