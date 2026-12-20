//! What a right click on a row or a button above the rows asks the script for.
use super::{Pane, label};
use eframe::egui::{self, PointerButton, Pos2};

#[test]
fn a_right_click_on_the_drum_phrase_or_its_render_asks_to_browse() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let below = |at: Pos2| at + egui::vec2(60.0, 20.0);
    let browse = |pane: &mut Pane, name| {
        let asked = pane.click_asks(below(label(&shapes, name)), PointerButton::Secondary);
        assert_eq!(asked.preview, None, "{name}");
        asked.browse
    };
    assert_eq!(browse(&mut pane, "drum.mid").as_deref(), Some("kit"));
    assert_eq!(browse(&mut pane, "drum.wav").as_deref(), Some("effect"));
    assert_eq!(browse(&mut pane, "chop.mid"), None);
    assert_eq!(browse(&mut pane, "result.wav"), None);
}

#[test]
fn each_button_asks_the_script_for_its_own_key() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let at = |name| label(&shapes, name) + egui::vec2(4.0, 4.0);
    let kit = pane.click_asks(at("drum kit"), PointerButton::Primary);
    assert_eq!((kit.preview, kit.browse.as_deref()), (None, Some("kit")));
    let effect = pane.click_asks(at("effect"), PointerButton::Primary);
    assert_eq!(
        (effect.preview, effect.browse.as_deref()),
        (None, Some("effect"))
    );
    let pattern = pane.click_asks(at("drum pattern"), PointerButton::Primary);
    assert_eq!(
        (pattern.preview, pattern.browse.as_deref()),
        (None, Some("pattern"))
    );
}
