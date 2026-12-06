//! The measure numbers of `builtin/song` as the A-B repeat's band, driven with the pointer: a
//! left drag sets the range, a right click or drag moves its nearer end, a left click clears
//! it, and `▶` plays from its first measure. The range is drawn as the numbers' ground.
use super::{text_rect, Song};
use eframe::egui::{epaint::Shape, Color32, Event, Modifiers, PointerButton, Pos2, Rect};
use repl_extension_api::pattern_song::Action;

/// `builtin`'s ground of a repeated range.
fn ground_color() -> Color32 {
    Color32::from_rgb(0x66, 0xd9, 0xef).gamma_multiply(0.3)
}

/// On the number of `measure`, in the measures' row.
fn header(measure: u32) -> impl Fn(&[Shape]) -> Pos2 {
    move |shapes| {
        let number = text_rect(shapes, &measure.to_string());
        Pos2::new(number.left() + 20.0, number.center().y)
    }
}

fn song(repeat: Option<(u32, u32)>) -> Song {
    let mut song = Song::new();
    song.repeat = repeat;
    song
}

fn right(song: &mut Song, from: u32, to: u32) -> Vec<Action> {
    song.drag_with(PointerButton::Secondary, header(from), header(to))
}

/// The measures under the drawn range's ground, of measures 1 to 6.
fn drawn_range(shapes: &[Shape]) -> Vec<u32> {
    fn grounds(shape: &Shape, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) if r.fill == ground_color() => found.push(r.rect),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| grounds(s, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    shapes.iter().for_each(|s| grounds(s, &mut found));
    (1..=6)
        .filter(|&m| found.iter().any(|r| r.contains(header(m)(shapes))))
        .collect()
}

#[test]
fn a_left_drag_on_the_measures_repeats_them_either_way() {
    let set = [Action::SetRepeat { a: 2, b: 3 }];
    assert_eq!(song(None).drag(header(2), header(3)), set);
    assert_eq!(song(None).drag(header(3), header(2)), set);
}

#[test]
fn a_left_drag_draws_its_range_before_it_is_released() {
    let mut song = song(None);
    song.frame(vec![]);
    let (shapes, _) = song.frame(vec![]);
    let (from, to) = (header(2)(&shapes), header(4)(&shapes));
    let press = Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    let mut actions = vec![];
    for events in [vec![Event::PointerMoved(from)], vec![press]] {
        actions.extend(song.frame(events).1);
    }
    let mut shapes = vec![];
    for step in 1..=6 {
        let at = from.lerp(to, step as f32 / 6.0);
        let (drawn, asked) = song.frame(vec![Event::PointerMoved(at)]);
        (shapes, actions) = (drawn, [actions, asked].concat());
    }
    assert_eq!(actions, []);
    assert_eq!(drawn_range(&shapes), [2, 3, 4]);
}

#[test]
fn the_range_is_drawn_on_its_measures_numbers() {
    let mut song = song(Some((2, 3)));
    song.frame(vec![]);
    let (shapes, _) = song.frame(vec![]);
    assert_eq!(drawn_range(&shapes), [2, 3]);
    let mut none = Song::new();
    none.frame(vec![]);
    assert!(drawn_range(&none.frame(vec![]).0).is_empty());
}

#[test]
fn a_right_click_moves_the_nearer_end_and_a_tie_moves_a() {
    assert_eq!(
        right(&mut song(Some((2, 3))), 4, 4),
        [Action::SetRepeat { a: 2, b: 4 }]
    );
    assert_eq!(
        right(&mut song(Some((2, 3))), 1, 1),
        [Action::SetRepeat { a: 1, b: 3 }]
    );
    assert_eq!(
        right(&mut song(Some((2, 4))), 3, 3),
        [Action::SetRepeat { a: 3, b: 4 }]
    );
}

#[test]
fn a_right_drag_moves_the_nearer_end_once_released() {
    assert_eq!(
        right(&mut song(Some((2, 3))), 3, 5),
        [Action::SetRepeat { a: 2, b: 5 }]
    );
}

#[test]
fn a_right_click_without_a_range_does_nothing() {
    assert_eq!(right(&mut song(None), 2, 2), []);
    assert_eq!(right(&mut song(None), 2, 4), []);
}

#[test]
fn a_left_click_clears_the_range_and_does_nothing_without_one() {
    assert_eq!(
        song(Some((2, 3))).drag(header(5), header(5)),
        [Action::ClearRepeat]
    );
    assert_eq!(song(None).drag(header(5), header(5)), []);
}

#[test]
fn play_starts_at_the_ranges_first_measure() {
    let play = |shapes: &[Shape]| text_rect(shapes, "▶").center();
    let asked = |repeat| song(repeat).drag(play, play);
    let from = |measure| Action::PlaySong {
        measure,
        show: None,
    };
    assert_eq!(asked(Some((2, 3))), [from(2)]);
    assert_eq!(asked(None), [from(1)]);
}
