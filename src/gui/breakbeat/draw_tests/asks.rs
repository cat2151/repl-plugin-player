//! What a right click on a row or a button above the rows asks the script for.
use super::{Pane, label, labels};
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
    let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
    for (name, button, key) in [
        ("drum kit", left, Some("kit")),
        ("drum pattern", left, Some("pattern")),
        ("to timeline", left, Some("arrange")),
        ("Room", left, Some("effect:0")),
        ("Tape", left, Some("effect:1")),
        ("+", left, Some("effect:2")),
        ("Room", right, Some("effect-off:0")),
        ("Tape", right, Some("effect-off:1")),
        ("+", right, None),
    ] {
        let at = label(&shapes, name) + egui::vec2(2.0, 4.0);
        let asked = pane.click_asks(at, button);
        assert_eq!(
            (asked.preview, asked.browse.as_deref()),
            (None, key),
            "{name} {button:?}"
        );
    }
}

#[test]
fn without_effects_there_is_only_the_button_that_adds_one() {
    let mut pane = Pane::without_effects();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let names: Vec<String> = labels(&shapes).into_iter().map(|(text, _)| text).collect();
    assert_eq!(
        names[..5],
        ["drum kit", "drum pattern", "to timeline", "+", "drum.mid"]
    );
    let at = label(&shapes, "+") + egui::vec2(2.0, 4.0);
    let asked = pane.click_asks(at, PointerButton::Primary);
    assert_eq!(asked.browse.as_deref(), Some("effect:0"));
}
