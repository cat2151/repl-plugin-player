//! The player's browsers opened from the pane: a right click on `drum.mid` opens the drum kit
//! browser and on `drum.wav` the effect browser, as a user would. A stand-in player takes
//! the open request and offers one catalog entry with its state, as the user's pick in the
//! player's window; `drum.wav` is rendered anew with it and the result is placed and loops
//! again. The test offers an entry of each catalog that the snippet in the editor does not
//! name; which entries they hold is not asserted. While everything is made again the pane's row frames are drawn in a color they
//! do not have once the result loops.
use super::{CASE, ROWS, cell, dry::DRY, row_frames};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{
    host::PluginKey,
    patch_browser::{Kind, Link},
    resident_ipc::{self, NodePreset, Open, Selected, ToEditor, ToPlayer},
};
use eframe::egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Shape, TouchPhase,
    Vec2, vec2,
};
use serde_json::json;
use std::{
    collections::{BTreeSet, VecDeque},
    path::Path,
    process::Child,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// What each row browses for, browsed in this order.
pub(super) const BROWSED: [(&str, &str); 2] = [("kit", "drum.mid"), ("effect", "drum.wav")];

/// What the stand-in offers at the next request: the plugin, the display name and its state.
type Offer = (PluginKey, String, Vec<u8>);
static OFFERS: Mutex<VecDeque<Offer>> = Mutex::new(VecDeque::new());
/// The browsers the stand-in was asked to open, each with the preset to open on, and its
/// answers to its offers.
static OPENED: Mutex<Vec<(Open, Option<NodePreset>)>> = Mutex::new(Vec::new());
static ANSWERS: Mutex<Vec<ToPlayer>> = Mutex::new(Vec::new());

/// The app's later players are the stand-in.
pub(super) fn stand_in() {
    crate::patch_browse::start_with(|| Link::start(Path::new("stand-in"), launch));
}

fn launch(_: &Path, name: &str) -> std::io::Result<Option<Child>> {
    let name = name.to_owned();
    std::thread::spawn(move || serve(&name));
    Ok(None)
}

/// At each request to open a browser, offers the next offer for the browser opened and, once it is answered,
/// hides that browser; stays until the app drops the link.
fn serve(name: &str) {
    let Ok((mut out, mut input)) = resident_ipc::connect(name) else {
        return;
    };
    while let Ok(Some(message)) = input.receive::<ToPlayer>() {
        let (target, preset) = match message {
            ToPlayer::Open(target) => (target, None),
            // As the player takes it: an effect plugin has no event input here.
            ToPlayer::OpenNode(node) => {
                let kit = node.kit_target();
                let target = kit.unwrap_or_else(|| node.target(!node.event_input));
                (target, node.preset)
            }
            _ => continue,
        };
        OPENED.lock().unwrap().push((target, preset));
        let Some((plugin, patch, bytes)) = OFFERS.lock().unwrap().pop_front() else {
            continue;
        };
        let Ok(shared) = out.share(&bytes) else {
            return;
        };
        let selected = Selected {
            kit: None,
            reference: None,
            target,
            plugin,
            preset_name: Some(patch),
            state: shared.reference.clone(),
        };
        if out.send(&ToEditor::Selected(selected)).is_err() {
            return;
        }
        match input.receive::<ToPlayer>() {
            Ok(Some(answer)) => ANSWERS.lock().unwrap().push(answer),
            _ => return,
        }
        if out.send(&ToEditor::BrowserClosed { target }).is_err() {
            return;
        }
    }
}

/// The first entry of the catalog `key` browses that `code` does not name, as the stand-in
/// offers it: with the one the snippet uses, `drum.wav` would not change. Nor one of the
/// effects in use.
fn offer(key: &str, code: &str) -> Result<(Offer, Kind), String> {
    let (entries, kind, named) = match key {
        "kit" => (crate::patch_catalog::drum_kits()?, Kind::Kit, "patch"),
        _ => (crate::effect_catalog::list()?, Kind::Effect, "value"),
    };
    let in_use = effects()?;
    let entry = (entries.as_array().into_iter().flatten())
        .filter(|entry| !code.contains(entry[named].as_str().unwrap_or_default()))
        .find(|entry| {
            let name = entry["name"].as_str().unwrap_or_default();
            !in_use.iter().any(|used| used == short(name))
        })
        .ok_or(format!("No other entry to browse for {key}"))?;
    let text = |field: &str| entry[field].as_str().unwrap_or_default();
    let (format, id) = (text("format"), text("pluginId"));
    use crate::patch_state::{effect_reference, patch_reference, state_file};
    let (reference, shown) = match kind {
        Kind::Kit => (
            patch_reference(format, id, text("patch"))?,
            text("patch").to_owned(),
        ),
        _ => (
            effect_reference(format, id, text("preset"), text("value"))?,
            format!("{}: {}", text("plugin"), text("name")),
        ),
    };
    let file = state_file(reference)?;
    let plugin = PluginKey {
        format: format.into(),
        id: id.into(),
        name: text("plugin").into(),
        vendor: String::new(),
        bundle_path: String::new(),
    };
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(((plugin, shown, bytes), kind))
}

pub(super) fn buffer(name: &str) -> Result<Option<Arc<Vec<u8>>>, String> {
    let (_, buffers) = crate::buffers::with(|store| Ok(store.snapshot()))?;
    Ok(buffers.into_iter().find(|(n, _)| n == name).map(|(_, b)| b))
}

/// The pane's name for the effect `name`, of the catalog or as the player shows it, which has
/// the plugin before it.
pub(super) fn short(name: &str) -> &str {
    let name = name.rsplit(": ").next().unwrap_or_default();
    name.rsplit('/').next().unwrap_or_default()
}

/// The effects the pane has buttons for, in order.
pub(super) fn effects() -> Result<Vec<String>, String> {
    let bytes = buffer("effects.json")?.ok_or("No effects.json")?;
    serde_json::from_slice(&bytes).map_err(|e| format!("effects.json: {e}"))
}

/// The preset the browser of `kind` was last asked to open on; `None` before the stand-in was
/// asked for it since the last offer.
pub(super) fn opened_on(kind: Kind) -> Option<Option<NodePreset>> {
    let opened = OPENED.lock().unwrap();
    let asked = opened.iter().rfind(|(target, _)| {
        matches!(
            (kind, target),
            (Kind::Kit, Open::Kit { .. }) | (Kind::Effect, Open::Effect { .. })
        )
    });
    asked.map(|(_, preset)| preset.clone())
}

/// A buffer the snippet keeps for `key` holds the state offered.
pub(super) fn kept(key: &str, state: &[u8]) -> Result<bool, String> {
    let (_, buffers) = crate::buffers::with(|store| Ok(store.snapshot()))?;
    Ok(buffers.iter().any(|(name, bytes)| {
        name.starts_with(key) && name.ends_with(".state") && bytes[..] == *state
    }))
}

/// The RMS in dB of a float WAV's samples, to log how much a render changed.
fn rms_db(wav: Option<&[u8]>) -> Option<f64> {
    let mut reader = hound::WavReader::new(std::io::Cursor::new(wav?)).ok()?;
    let samples: Vec<f32> = reader.samples::<f32>().collect::<Result<_, _>>().ok()?;
    let sum: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
    Some(10.0 * (sum / samples.len().max(1) as f64 + 1e-30).log10())
}

/// A point inside the row `name` below its name, scrolled into the pane's view with the wheel
/// over what is shown of it, as a user would: the dock gives the pane a section shorter than its rows.
pub(super) fn scroll_to(harness: &mut Harness, name: &str) -> Result<Pos2, String> {
    scroll_to_text(harness, name, vec2(60.0, 20.0))
}

/// The point `offset` from the top left of the pane's text `name`, scrolled into view.
pub(super) fn scroll_to_text(
    harness: &mut Harness,
    name: &str,
    offset: Vec2,
) -> Result<Pos2, String> {
    // In a short section the buttons alone may fill the view.
    let buttons = ["drum kit", "drum pattern", "+"];
    let shown = [&ROWS[..], &[DRY], &buttons].concat();
    let mut seen = String::new();
    for _ in 0..40 {
        let shapes = harness.shapes();
        let row = shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == name => {
                Some((text.pos + offset, shape.clip_rect))
            }
            _ => None,
        });
        seen = format!("{row:?}");
        if let Some((at, clip)) = row
            && clip.shrink(4.0).contains(at)
        {
            return Ok(at);
        }
        let over = (shapes.iter())
            .find_map(|shape| match &shape.shape {
                Shape::Text(text)
                    if shown.contains(&text.galley.text()) && shape.clip_rect.is_positive() =>
                {
                    Some(shape.clip_rect)
                }
                _ => None,
            })
            .ok_or("Nothing of the pane is shown")?;
        // Up for a row above the view, down for one below it. A button out of view is not
        // drawn, and those are at the top.
        let up = row.is_none_or(|(at, _)| at.y < over.top());
        harness.frame(DEFAULT, vec![Event::PointerMoved(over.center())]);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, if up { 120.0 } else { -24.0 }),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: MouseWheelSource::Wheel,
        };
        harness.frame(DEFAULT, vec![wheel]);
        harness.settle(DEFAULT);
    }
    Err(format!("The wheel did not bring {name} into view: {seen}"))
}

/// A browse asked with a right click, the stand-in holding its offer.
pub(super) struct Asked {
    /// The name shown for what is offered.
    pub item: String,
    pub state: Vec<u8>,
    pub kind: Kind,
    pub clicked: Instant,
    /// How long the click's frames took.
    clicked_ms: u128,
}

/// Right-clicks the row of `key` with the stand-in's offer ready for the browser it opens.
pub(super) fn ask(harness: &mut Harness, (key, row): (&str, &str)) -> Result<Asked, String> {
    ask_at(harness, key, PointerButton::Secondary, |harness| {
        scroll_to(harness, row)
    })
}

/// Drops what the stand-in was asked for so far.
pub(super) fn forget() {
    OPENED.lock().unwrap().clear();
    ANSWERS.lock().unwrap().clear();
}

/// Clicks the point `at` gives with the stand-in's offer ready for the browser of `key`.
pub(super) fn ask_at(
    harness: &mut Harness,
    key: &str,
    button: PointerButton,
    at: impl FnOnce(&mut Harness) -> Result<Pos2, String>,
) -> Result<Asked, String> {
    let ((plugin, shown, state), kind) = offer(key, &harness.editor.code)?;
    let item = shown.clone();
    OFFERS
        .lock()
        .unwrap()
        .push_back((plugin, shown, state.clone()));
    forget();
    let at = at(harness)?;
    let clicked = Instant::now();
    harness.click(at, button);
    Ok(Asked {
        item,
        state,
        kind,
        clicked,
        clicked_ms: clicked.elapsed().as_millis(),
    })
}

/// Right-clicks the row of `key`, and frames until the stand-in was asked to open its browser,
/// its offer was taken and everything is made again with it and loops.
pub(super) fn browse(
    harness: &mut Harness,
    script: &Script,
    (key, row): (&str, &str),
) -> Result<(), String> {
    let drum = buffer("drum.wav")?;
    let Asked {
        item,
        state,
        kind,
        clicked,
        clicked_ms,
    } = ask(harness, (key, row))?;

    let deadline = clicked + Duration::from_secs(90);
    let mut next_check = Instant::now();
    let (mut opened, mut drum_made) = (None, None);
    // The row frames' colors drawn while making, and the frames counted.
    let (mut making_colors, mut making_frames) = (BTreeSet::new(), 0);
    loop {
        let fail = |what: &str| {
            Err(format!(
                "Browsing for {key} with {item:?}: {what}; opened {:?}, answers {:?}",
                OPENED.lock().unwrap(),
                ANSWERS.lock().unwrap()
            ))
        };
        if Instant::now() >= deadline {
            return fail("no new result was placed");
        }
        listen(harness, 20)?;
        if crate::buffers::making() {
            making_frames += 1;
            making_colors.extend(row_frames(harness).into_iter().map(|row| row.2));
        }
        if opened.is_none() && opened_on(kind).is_some() {
            opened = Some(clicked.elapsed().as_millis());
        }
        if drum_made.is_none() && buffer("drum.wav")?.as_deref() != drum.as_deref() {
            if opened.is_none() {
                return fail("drum.wav changed before the browser was opened");
            }
            drum_made = Some(clicked.elapsed().as_millis());
        }
        if drum_made.is_some() && Instant::now() >= next_check {
            next_check = Instant::now() + Duration::from_millis(100);
            let placed = cell(harness, script, "placed")?;
            if placed["clips"].as_f64() == Some(1.0) && placed["playing"] == true {
                break;
            }
        }
    }
    let answers = std::mem::take(&mut *ANSWERS.lock().unwrap());
    // The selection's state is what the new making loaded.
    let kept = kept(key, &state)?;
    if answers != [ToPlayer::Applied(Ok(()))] || !kept {
        return Err(format!(
            "Browsing for {key} with {item:?}: answers {answers:?}, state kept {kept}"
        ));
    }
    listen(harness, 200)?;
    let idle_colors: BTreeSet<[u8; 4]> = row_frames(harness).into_iter().map(|r| r.2).collect();
    let making_only: Vec<_> = making_colors.difference(&idle_colors).collect();
    let opened_targets = format!("{:?}", OPENED.lock().unwrap());
    let details = json!({"case": CASE, "key": key, "row": row, "item": item,
        "opened": opened_targets, "clicked_ms": clicked_ms, "opened_ms": opened,
        "drum_db": [rms_db(drum.as_deref().map(|d| &d[..])),
            rms_db(buffer("drum.wav")?.as_deref().map(|d| &d[..]))],
        "drum_made_ms": drum_made, "placed_ms": clicked.elapsed().as_millis(),
        "making_frames": making_frames, "making_colors": making_colors,
        "idle_colors": idle_colors});
    control(harness)?
        .log
        .event("amen_break_browse", details.clone())?;
    if making_only.is_empty() {
        return Err(format!(
            "Browsing for {key}: no row frame was drawn in a color of its own while making: {details}"
        ));
    }
    Ok(())
}
