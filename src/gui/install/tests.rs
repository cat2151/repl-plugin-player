use super::*;
use crate::gui::dock::{
    Pane,
    harness::{DEFAULT, Harness},
};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape};

const OFFER: &str = "No instrument found";
const LATER: &str = "Later";
const INSTALLING: &str = "Installing Surge XT";
const LOADING: &str = "4/4 Loading Surge XT…";
const FAILED: &str = "Could not install";

const MISSING: Preparation = Preparation {
    missing: true,
    ready: false,
    failed: false,
};
const PREPARING: Preparation = Preparation {
    missing: false,
    ready: false,
    failed: false,
};
const READY: Preparation = Preparation {
    missing: false,
    ready: true,
    failed: false,
};
const ERROR: Preparation = Preparation {
    missing: false,
    ready: false,
    failed: true,
};

/// The dialog over the buttons of the main pane.
struct Screen {
    ctx: egui::Context,
    installer: Installer,
    texts: Vec<(String, Rect)>,
    drawn: bool,
    rescans: usize,
}

fn texts(shape: &Shape, found: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(text) => found.push((
            text.galley.text().to_owned(),
            Rect::from_min_size(text.pos, text.galley.size()),
        )),
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, found)),
        _ => {}
    }
}

fn escape_key() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

impl Screen {
    fn new(japanese: bool) -> Self {
        let ctx = egui::Context::default();
        crate::i18n::fonts(&ctx);
        Self {
            ctx,
            installer: Installer::new(japanese),
            texts: vec![],
            drawn: false,
            rescans: 0,
        }
    }

    fn frame(&mut self, state: Preparation, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, DEFAULT)),
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| {
            let button = self.installer.buttons(ui, state.missing);
            let shown = self.installer.show(ui.ctx(), state);
            self.drawn = shown.drawn;
            self.rescans += usize::from(button) + usize::from(shown.rescan);
        });
        self.texts.clear();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut self.texts);
        }
        output.drop_without_applying_deltas();
    }

    /// A modal is measured on its first frame and painted on the second.
    fn settle(&mut self, state: Preparation) {
        for _ in 0..3 {
            self.frame(state, vec![]);
        }
    }

    fn has(&self, needle: &str) -> bool {
        self.texts.iter().any(|(text, _)| text == needle)
    }

    fn click(&mut self, state: Preparation, needle: &str) {
        let (_, rect) = (self.texts.iter())
            .find(|(text, _)| text == needle)
            .unwrap_or_else(|| panic!("{needle:?} is not drawn: {:?}", self.texts));
        let pos = rect.center();
        self.frame(state, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(state, vec![button]);
        }
    }

    fn escape(&mut self, state: Preparation) {
        self.frame(state, vec![escape_key()]);
    }
}

#[test]
fn a_dismissed_offer_returns_only_from_the_main_pane() {
    let mut screen = Screen::new(false);
    screen.settle(PREPARING);
    assert!(!screen.drawn);
    screen.settle(MISSING);
    assert!(screen.has(OFFER));
    screen.click(MISSING, LATER);
    screen.settle(MISSING);
    assert!(!screen.has(OFFER) && !screen.drawn);
    screen.click(MISSING, t("install_show"));
    screen.settle(MISSING);
    assert!(screen.has(OFFER));
    screen.escape(MISSING);
    screen.settle(MISSING);
    assert!(!screen.has(OFFER));
    assert_eq!(screen.rescans, 0);

    screen.click(MISSING, t("install_rescan"));
    assert_eq!(screen.rescans, 1);
    // A scan can end before a frame sees `missing` cleared.
    screen.settle(MISSING);
    assert!(screen.has(OFFER));
}

#[test]
fn an_install_rescans_once_and_the_outcome_ends_its_dialog() {
    for (outcome, offered) in [(READY, false), (MISSING, true), (ERROR, false)] {
        let mut screen = Screen::new(false);
        screen.settle(MISSING);
        let end = screen.installer.dialog.begin_test_install();
        screen.settle(MISSING);
        assert!(screen.has(INSTALLING));
        end(Ok(()));
        screen.frame(MISSING, vec![]);
        assert_eq!(screen.rescans, 1);
        screen.settle(PREPARING);
        assert!(screen.has(LOADING));
        screen.settle(outcome);
        assert_eq!(screen.has(OFFER), offered);
        assert_eq!(screen.drawn, offered);
        assert!(!screen.has(INSTALLING));
        assert_eq!(screen.rescans, 1);
    }
}

#[test]
fn a_scan_that_cannot_start_leaves_the_error_and_the_buttons() {
    let failed = Preparation {
        failed: true,
        ..MISSING
    };
    let mut screen = Screen::new(false);
    screen.settle(MISSING);
    screen.installer.dialog.begin_test_install()(Ok(()));
    screen.frame(MISSING, vec![]);
    screen.settle(failed);
    assert!(!screen.drawn);
    screen.click(failed, t("install_show"));
    screen.settle(failed);
    assert!(screen.has(OFFER));
}

#[test]
fn a_closed_install_keeps_running_and_shows_its_failure() {
    let mut screen = Screen::new(false);
    screen.settle(MISSING);
    let end = screen.installer.dialog.begin_test_install();
    screen.settle(MISSING);
    screen.escape(MISSING);
    screen.settle(MISSING);
    assert!(!screen.drawn);
    for button in ["install_show", "install_rescan"] {
        screen.click(MISSING, t(button));
        screen.settle(MISSING);
        assert!(!screen.drawn);
    }
    assert_eq!(screen.rescans, 0);
    end(Err("winget's last line".into()));
    screen.settle(MISSING);
    assert!(screen.has(FAILED) && screen.has("winget's last line"));
    assert_eq!(screen.rescans, 0);
}

fn is_japanese(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}')
}

#[test]
fn the_dialog_is_in_one_language_with_its_glyphs() {
    for japanese in [false, true] {
        let mut screen = Screen::new(japanese);
        screen.settle(MISSING);
        let mut drawn = String::new();
        let mut collect = |screen: &Screen| {
            drawn.extend(screen.texts.iter().map(|(text, _)| text.as_str()));
        };
        collect(&screen);
        let end = screen.installer.dialog.begin_test_install();
        screen.settle(MISSING);
        collect(&screen);
        end(Ok(()));
        screen.settle(PREPARING);
        collect(&screen);
        assert_eq!(drawn.chars().any(is_japanese), japanese, "{drawn}");
        let font = egui::FontId::proportional(14.0);
        for c in drawn.chars().filter(|c| !c.is_control()) {
            assert!(
                screen.ctx.fonts_mut(|fonts| fonts.has_glyph(&font, c)),
                "{c:?}"
            );
        }
    }
}

/// Whether the dialog and the overlay were drawn, and the texts, as `App::ui` draws them after the dock.
fn editor_frame(
    harness: &mut Harness,
    state: Preparation,
    events: Vec<Event>,
) -> ((bool, bool), Vec<String>) {
    let editor = &mut harness.editor;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, DEFAULT)),
        events,
        ..Default::default()
    };
    let output = harness.ctx.run_ui(input, |ui| {
        editor
            .startup
            .update(state.ready, state.failed || state.missing);
        editor.dock(ui, editor.startup.is_preparing(), false);
        let ctx = ui.ctx().clone();
        editor.show_preparation_of(&ctx, state);
    });
    let mut found = vec![];
    for clipped in &output.shapes {
        texts(&clipped.shape, &mut found);
    }
    output.drop_without_applying_deltas();
    let has = |needle: &str| found.iter().any(|(text, _)| text == needle);
    let drawn = (has(OFFER) || has(INSTALLING), has(t("m010")));
    assert_ne!(drawn, (true, true));
    (drawn, found.into_iter().map(|(text, _)| text).collect())
}

#[test]
fn the_dialog_needs_no_main_pane_and_never_shares_a_frame_with_the_overlay() {
    let mut harness = Harness::new();
    let tree = &mut harness.editor.layout.tree;
    let main = tree.tiles.find_pane(&Pane::Main).unwrap();
    tree.remove_recursively(main);
    let settle = |harness: &mut Harness, state| {
        for _ in 0..3 {
            editor_frame(harness, state, vec![]);
        }
        editor_frame(harness, state, vec![]).0
    };
    let (dialog, overlay, neither) = ((true, false), (false, true), (false, false));
    assert_eq!(settle(&mut harness, PREPARING), overlay);
    assert_eq!(settle(&mut harness, MISSING), dialog);
    let end = harness.editor.installer.dialog.begin_test_install();
    assert_eq!(settle(&mut harness, MISSING), dialog);
    harness.editor.error = "before the scan".into();
    end(Ok(()));
    editor_frame(&mut harness, MISSING, vec![]);
    assert!(harness.editor.error.is_empty());
    assert_eq!(settle(&mut harness, PREPARING), dialog);
    // Closing the last step gives the frame after it to the overlay.
    editor_frame(&mut harness, PREPARING, vec![escape_key()]);
    assert_eq!(settle(&mut harness, PREPARING), overlay);
    assert_eq!(settle(&mut harness, READY), neither);
}

#[test]
fn an_error_after_the_install_is_readable_in_the_main_pane() {
    let mut harness = Harness::new();
    let settle = |harness: &mut Harness, state| {
        for _ in 0..3 {
            editor_frame(harness, state, vec![]);
        }
        editor_frame(harness, state, vec![])
    };
    settle(&mut harness, MISSING);
    harness.editor.installer.dialog.begin_test_install()(Ok(()));
    assert_eq!(settle(&mut harness, PREPARING).0, (true, false));
    harness.editor.error = "the scan failed".into();
    let (drawn, texts) = settle(&mut harness, ERROR);
    assert_eq!(drawn, (false, false));
    assert!(texts.iter().any(|text| text == "the scan failed"));
}
