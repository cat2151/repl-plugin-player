use super::*;
use eframe::egui::{LayerId, Pos2, pos2, vec2};

const SIZE: [i32; 2] = [600, 300];

fn room(visible: Rect, origin: Pos2) -> Room {
    Room {
        instance: 7,
        window: egui::ViewportId::ROOT,
        visible,
        origin,
        layer: LayerId::background(),
    }
}

fn open() -> Covers {
    Covers {
        everything: false,
        areas: vec![],
    }
}

/// `Covers` at the end of a frame of `draw`, the third so that areas know their sizes.
fn covers(draw: impl Fn(&egui::Context)) -> Covers {
    let ctx = egui::Context::default();
    let mut covers = None;
    for _ in 0..3 {
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("below"));
            draw(ui.ctx());
            covers = Some(Covers::read(ui.ctx(), false));
        });
        output.drop_without_applying_deltas();
    }
    covers.unwrap()
}

#[test]
fn points_become_physical_pixels_of_the_window() {
    let at = |scale: f32| {
        let size = vec2(SIZE[0] as f32, SIZE[1] as f32) / scale;
        let room = room(
            Rect::from_min_size(pos2(20.0, 41.0), size),
            pos2(20.0, 41.0),
        );
        shown(&room, SIZE, scale, &open()).unwrap()
    };
    let whole = [0, 0, 600, 300];
    let expected = |at| Shown { at, clip: whole };
    assert_eq!(at(1.0), expected([20, 41]));
    // 41 points are 61.5 pixels.
    assert_eq!(at(1.5), expected([30, 62]));
}

#[test]
fn a_small_pane_shows_the_part_scrolled_to() {
    let pane = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
    let clip = |scale, scrolled: egui::Vec2| {
        let room = room(pane, pane.min - scrolled);
        shown(&room, SIZE, scale, &open()).unwrap()
    };
    let expected = |at, clip| Shown { at, clip };
    let top = [0, 0, 200, 100];
    assert_eq!(clip(1.0, vec2(0.0, 0.0)), expected([100, 50], top));
    let moved = [30, 40, 230, 140];
    assert_eq!(clip(1.0, vec2(30.0, 40.0)), expected([70, 10], moved));
    let scaled = [45, 60, 345, 210];
    assert_eq!(clip(1.5, vec2(30.0, 40.0)), expected([105, 15], scaled));
}

#[test]
fn a_pane_without_room_hides_the_editor() {
    let none = Rect::from_min_size(pos2(100.0, 50.0), vec2(0.0, 100.0));
    assert_eq!(shown(&room(none, none.min), SIZE, 1.0, &open()), None);
    let pane = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
    let past = room(pane, pane.min - vec2(0.0, 300.0));
    assert_eq!(shown(&past, SIZE, 1.0, &open()), None);
}

#[test]
fn an_area_hides_only_the_editors_it_overlaps() {
    let covers = covers(|ctx| {
        egui::Area::new(egui::Id::unique("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(100.0, 100.0))
            .show(ctx, |ui| ui.allocate_space(vec2(50.0, 50.0)));
    });
    let hidden = |min: Pos2| {
        let room = room(Rect::from_min_size(min, vec2(40.0, 40.0)), min);
        shown(&room, SIZE, 1.0, &covers).is_none()
    };
    assert!(hidden(pos2(80.0, 80.0)));
    assert!(!hidden(pos2(300.0, 80.0)));
}

#[test]
fn a_dialog_hides_every_editor() {
    let room = room(Rect::from_min_size(Pos2::ZERO, vec2(9.0, 9.0)), Pos2::ZERO);
    assert!(shown(&room, SIZE, 1.0, &covers(|_| {})).is_some());
    let covers = covers(|ctx| {
        egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| ui.label("in the middle"));
    });
    assert!(shown(&room, SIZE, 1.0, &covers).is_none());
}
