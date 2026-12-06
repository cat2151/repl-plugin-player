//! `builtin/voicevox` drawn headless through the DLL's drawing probe.
use crate::extension::tests::{context, frame};
use eframe::egui::{self, epaint::Shape, Event, Modifiers, PointerButton, Rect};
use voicevox_voices::Voice;

/// The engine's singers as the pane gets them: `None` while loading, else the list or
/// the error.
type Voices<'a> = Option<Result<&'a [Voice], &'a str>>;

type Draw = fn(&mut egui::Ui, Voices, Option<&str>, Option<&str>, &[&str]) -> Option<u32>;

fn voice(uuid: &str, name: &str, style_id: u32, style_name: &str) -> Voice {
    Voice {
        speaker_uuid: uuid.into(),
        name: name.into(),
        style_id,
        style_name: style_name.into(),
    }
}

fn voices() -> Vec<Voice> {
    vec![
        voice("z", "ずんだもん", 3003, "ノーマル"),
        voice("z", "ずんだもん", 3001, "あまあま"),
        voice("m", "四国めたん", 3002, "ノーマル"),
        voice("m", "四国めたん", 3000, "あまあま"),
        voice("t", "春日部つむぎ", 3008, "ノーマル"),
    ]
}

/// The names the caret's cell gives, and the style id the pane hands over when clicked.
struct Named<'a> {
    character: Option<&'a str>,
    style: Option<&'a str>,
    with_look: &'a [&'a str],
    clicked: std::cell::Cell<Option<u32>>,
}

fn named<'a>(character: &'a str, style: &'a str) -> Named<'a> {
    Named {
        character: Some(character),
        style: Some(style),
        with_look: &[],
        clicked: std::cell::Cell::new(None),
    }
}

fn draw(ctx: &egui::Context, voices: Voices, cell: &Named, events: Vec<Event>) -> Vec<Shape> {
    // SAFETY: The signature of the DLL's export.
    let pane: Draw =
        unsafe { crate::extension::probe("builtin", b"repl_voicevox_draw_probe") }.unwrap();
    frame(ctx, 0.0, events, |ui| {
        if let Some(style_id) = pane(ui, voices, cell.character, cell.style, cell.with_look) {
            cell.clicked.set(Some(style_id));
        }
    })
}

/// Each drawn text with its rectangle, top to bottom.
fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) => Some((
                text.galley.text().to_owned(),
                Rect::from_min_size(text.pos, text.galley.size()),
            )),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    found
}

fn names(shapes: &[Shape]) -> Vec<String> {
    texts(shapes).into_iter().map(|(text, _)| text).collect()
}

/// The style id a click on `label` (the `column`th from the left) hands the app.
fn click(
    ctx: &egui::Context,
    list: &[Voice],
    cell: &Named,
    shapes: &[Shape],
    label: &str,
    column: usize,
) -> Option<u32> {
    let mut found: Vec<_> = texts(shapes)
        .into_iter()
        .filter(|(text, _)| text == label)
        .collect();
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    let at = found
        .get(column)
        .unwrap_or_else(|| panic!("{label:?} in column {column} is not drawn"))
        .1
        .center();
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [Event::PointerMoved(at), press(true), press(false)] {
        draw(ctx, Some(Ok(list)), cell, vec![event]);
    }
    cell.clicked.take()
}

#[test]
fn the_named_character_lists_its_styles_and_a_click_hands_over_a_style() {
    let ctx = context();
    crate::i18n::fonts(&ctx);
    let list = voices();
    let cell = named("四国めたん", "ノーマル");
    let shapes = draw(&ctx, Some(Ok(&list)), &cell, vec![]);
    let shown = names(&shapes);
    println!("{shown:?}");
    for character in ["ずんだもん", "四国めたん", "春日部つむぎ"] {
        assert_eq!(shown.iter().filter(|text| *text == character).count(), 1);
    }
    // Only the named character's styles are listed.
    assert_eq!(shown.iter().filter(|text| *text == "ノーマル").count(), 1);
    assert_eq!(shown.iter().filter(|text| *text == "あまあま").count(), 1);

    let click = |label, column| click(&ctx, &list, &cell, &shapes, label, column);
    assert_eq!(click("あまあま", 0), Some(3000));
    // A character hands over its first style.
    assert_eq!(click("ずんだもん", 0), Some(3003));
    // The named character is already chosen.
    assert_eq!(click("四国めたん", 0), None);
}

#[test]
fn a_failed_fetch_shows_its_error_and_an_unnamed_cell_lists_the_first_styles() {
    let ctx = context();
    let cell = named("ずんだもん", "ノーマル");
    let shapes = draw(&ctx, Some(Err("VOICEVOX /singers: refused")), &cell, vec![]);
    assert_eq!(names(&shapes), ["VOICEVOX /singers: refused"]);

    let list = voices();
    let unnamed = Named {
        character: None,
        style: None,
        with_look: &[],
        clicked: std::cell::Cell::new(None),
    };
    let mut shown = names(&draw(&ctx, Some(Ok(&list)), &unnamed, vec![]));
    shown.sort();
    let mut expected = [
        "ずんだもん",
        "ノーマル",
        "あまあま",
        "四国めたん",
        "春日部つむぎ",
    ];
    expected.sort();
    assert_eq!(shown, expected);
}

#[test]
fn the_characters_with_a_look_come_first_on_a_tint() {
    let ctx = context();
    crate::i18n::fonts(&ctx);
    let list = voices();
    let mut cell = named("ずんだもん", "ノーマル");
    let with_look = ["春日部つむぎ", "四国めたん"];
    cell.with_look = &with_look;
    let shapes = draw(&ctx, Some(Ok(&list)), &cell, vec![]);
    let characters = ["ずんだもん", "四国めたん", "春日部つむぎ"];
    let drawn: Vec<_> = texts(&shapes)
        .into_iter()
        .filter(|(text, _)| characters.contains(&text.as_str()))
        .collect();
    let order: Vec<_> = drawn.iter().map(|(text, _)| text.as_str()).collect();
    // The engine's order is kept within each group.
    assert_eq!(order, ["四国めたん", "春日部つむぎ", "ずんだもん"]);

    let tint = ctx
        .global_style()
        .visuals
        .selection
        .bg_fill
        .gamma_multiply(0.2);
    let tinted: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == tint => Some(rect.rect),
            _ => None,
        })
        .collect();
    let on_tint: Vec<_> = drawn
        .iter()
        .filter(|(_, rect)| tinted.iter().any(|tint| tint.contains(rect.center())))
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(on_tint, ["四国めたん", "春日部つむぎ"]);
}

#[test]
fn the_fetch_from_an_engine_that_is_not_running_is_drawn_as_its_error() {
    // SAFETY: The signature of the DLL's export.
    let fetch: fn(&str) -> Result<Vec<Voice>, String> =
        unsafe { crate::extension::probe("builtin", b"repl_voicevox_fetch") }.unwrap();
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let error = fetch(&format!("http://127.0.0.1:{port}")).unwrap_err();
    assert!(error.starts_with("VOICEVOX /singers: "), "{error}");
    let ctx = context();
    let shapes = draw(
        &ctx,
        Some(Err(&error)),
        &named("ずんだもん", "ノーマル"),
        vec![],
    );
    assert_eq!(names(&shapes), [error]);
}

#[test]
fn a_failed_list_is_fetched_again_after_the_retry_interval() {
    type Held = Option<Result<std::sync::Arc<[Voice]>, String>>;
    // SAFETY: The signatures of the DLL's exports.
    let (due, retry) = unsafe {
        (
            crate::extension::probe::<fn(Held, bool, Option<std::time::Duration>) -> bool>(
                "builtin",
                b"repl_voicevox_due",
            )
            .unwrap(),
            crate::extension::probe::<fn() -> std::time::Duration>(
                "builtin",
                b"repl_voicevox_retry",
            )
            .unwrap()(),
        )
    };
    let ready = || Some(Ok(vec![Voice::default()].into()));
    let failed = || Some(Err("down".to_owned()));
    assert!(due(None, false, None));
    assert!(!due(None, true, None));
    assert!(!due(ready(), false, None));
    assert!(!due(failed(), false, Some(retry / 2)));
    assert!(due(failed(), false, Some(retry)));
    assert!(!due(failed(), true, Some(retry * 2)));
}
