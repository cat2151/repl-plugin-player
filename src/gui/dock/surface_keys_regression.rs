//! The end of `--e2e keys`: a script surface gets the keys as soon as its own OS window
//! opens. Docked, it gets them after a click in it or `focus_next_pane`, and leaves them to
//! the editor while that has the focus.
use super::{
    Pane,
    harness::{DEFAULT, Harness},
};
use crate::{
    e2e_script::Script,
    keybinds::{self, Command},
};
use eframe::egui::{self, Event, PointerButton, Pos2, RawInput, Rect};
use std::cell::RefCell;

const ID: &str = "e2e-keys";

thread_local! {
    /// The input of the surface's OS window in its next frame.
    static TYPED: RefCell<Vec<Event>> = RefCell::default();
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    crate::script_ui::enable(true);
    let result = steps(harness, script);
    crate::script_ui::enable(false);
    result
}

fn steps(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let input = RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, egui::ViewportInfo::default())).collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
            events: TYPED.take(),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        ctx.run_ui(input, |ui| contents(ui))
            .drop_without_applying_deltas();
    });
    let app = harness.editor.control.as_mut().ok_or("no engine")?;
    app.run(script.cell("surface")?)?;
    harness.settle(DEFAULT);
    for event in stroke("A")? {
        TYPED.set(vec![event]);
        harness.frame(DEFAULT, vec![]);
    }
    expect(harness, script, "in its own window", "down A,up A")?;

    harness.ctx.set_embed_viewports(true);
    harness.settle(DEFAULT);
    harness.dock()?;
    let pane = Pane::Surface(ID.into());
    harness.heighten(&pane)?;
    let editor = egui::Id::unique("script_text");
    harness.editor.code = String::new();
    focus(harness, editor);
    press(harness, "A", "a")?;
    expect(harness, script, "while the editor has the focus", "")?;
    typed(harness, "a")?;

    let tiles = &harness.editor.layout.tree.tiles;
    let body = tiles.find_pane(&pane).and_then(|tile| tiles.rect(tile));
    let body = body.ok_or("the surface has no rect")?;
    harness.click(body.center(), PointerButton::Primary);
    press(harness, "S", "s")?;
    expect(harness, script, "after a click", "down S,up S")?;
    typed(harness, "a")?;

    focus(harness, editor);
    let surface = crate::script_ui::surface::focus_id(ID);
    for _ in 0..20 {
        press(harness, keybinds::text(Command::FocusNextPane), "")?;
        if harness.ctx.memory(|memory| memory.has_focus(surface)) {
            press(harness, "1", "1")?;
            return expect(harness, script, "after focus_next_pane", "down 1,up 1");
        }
    }
    Err("focus_next_pane never reached the surface".into())
}

fn focus(harness: &mut Harness, id: egui::Id) {
    harness.ctx.memory_mut(|memory| memory.request_focus(id));
    harness.settle(DEFAULT);
}

fn stroke(key: &str) -> Result<[Event; 2], String> {
    let event = |pressed| keybinds::key_event(key, pressed).ok_or(format!("{key} is not a key"));
    Ok([event(true)?, event(false)?])
}

/// Presses and releases `key` in the main window with the text it types.
fn press(harness: &mut Harness, key: &str, text: &str) -> Result<(), String> {
    let [down, up] = stroke(key)?;
    let text = (!text.is_empty()).then(|| Event::Text(text.into()));
    harness.frame(DEFAULT, [down].into_iter().chain(text).collect());
    harness.frame(DEFAULT, vec![up]);
    harness.settle(DEFAULT);
    Ok(())
}

fn typed(harness: &Harness, code: &str) -> Result<(), String> {
    let found = &harness.editor.code;
    (found == code)
        .then_some(())
        .ok_or(format!("the editor holds {found:?}, not {code:?}"))
}

/// The script polled the key events `keys` since the last call.
fn expect(harness: &mut Harness, script: &Script, when: &str, keys: &str) -> Result<(), String> {
    let app = harness.editor.control.as_mut().ok_or("no engine")?;
    let polled = app.eval(script.cell("surface keys")?, "E2E: surface keys")?;
    (polled == format!("{keys:?}"))
        .then_some(())
        .ok_or(format!("{when} the surface got {polled}, not {keys:?}"))
}
