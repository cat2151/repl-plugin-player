//! `repl.patchBrowser`: the player's patch, effect or drum kit browser as events for a
//! script, which applies the sounds itself. Unless the script opened it with
//! `cell:false`, the last selection the script accepted becomes one cell,
//! written by the GUI after the script returns.
use crate::{
    host::PluginKey,
    i18n::t,
    patch_browser::{self, Event, Kind, Link},
    resident_ipc::{self, NodeBrowser, NodePreset, Selected},
    snippets::Snippet,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Browser {
    link: Option<Link>,
    start: Start,
    /// The track being browsed, which the chosen patch's cell sets.
    track: i64,
    /// Whether accepted selections become a cell.
    cell: bool,
    /// The cell of the selection awaiting its answer.
    offered: Option<Snippet>,
    /// The cell of the last selection answered without an error.
    accepted: Option<Snippet>,
    /// Node instance and project load count for the GUI's open request.
    node_instance: Option<(i32, u64)>,
}

thread_local! {
    static BROWSER: RefCell<Browser> = RefCell::new(Browser {
        link: None,
        start: start_player,
        track: 0,
        cell: true,
        offered: None,
        accepted: None,
        node_instance: None,
    });
}

/// Connects to a newly started player.
pub type Start = fn() -> Result<Link, String>;

fn start_player() -> Result<Link, String> {
    Link::start(&patch_browser::player()?, patch_browser::spawn)
}

/// Later players on this thread come from `start` instead of the real one.
pub fn start_with(start: Start) {
    BROWSER.with_borrow_mut(|b| b.start = start);
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    BROWSER.with_borrow_mut(|browser| match api {
        "patchBrowser.open" => {
            let track = input["track"]
                .as_i64()
                .ok_or_else(|| t("patch_browse_02"))?;
            let kind = match input["kind"].as_str() {
                None | Some("patch") => Kind::Patch,
                Some("effect") => Kind::Effect,
                Some("kit") => Kind::Kit,
                Some(other) => {
                    return Err(crate::i18n::render(
                        "patch_browse_03",
                        &[("kind", other.to_string())],
                    ));
                }
            };
            let cell = input["cell"].as_bool().unwrap_or(true);
            let node = opening_on(kind, &input["current"])?;
            browser.open(track, kind, cell, node).map(|()| Value::Null)
        }
        "patchBrowser.poll" => Ok(Value::Array(browser.poll())),
        "patchBrowser.answer" => {
            let result = match &input["error"] {
                Value::Null => Ok(()),
                error => Err(error.as_str().map_or(error.to_string(), str::to_owned)),
            };
            browser.answer(result).map(|()| Value::Null)
        }
        other => Err(crate::i18n::render("f027", &[("other", other.to_string())])),
    })
}

/// A number for a [`NodeBrowser`] of its own: the player gives it back with each selection and
/// when the browser closes, which tells those of an earlier one apart.
pub fn next_request() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The request for the browser of `kind` with the sound `current` selected in it; `None` without
/// one, when the browser opens where it was left.
fn opening_on(kind: Kind, current: &Value) -> Result<Option<NodeBrowser>, String> {
    if current.is_null() {
        return Ok(None);
    }
    let text = |key: &str| {
        current[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("Expected a string current.{key}"))
    };
    let preset = text("preset")?;
    Ok(Some(NodeBrowser {
        request: next_request(),
        master: false,
        plugin: PluginKey {
            format: text("format")?,
            id: text("pluginId")?,
            name: text("plugin")?,
            vendor: String::new(),
            bundle_path: String::new(),
        },
        event_input: kind != Kind::Effect,
        // What makes the player open its drum kit browser and not the patch browser.
        drum_track: (kind == Kind::Kit).then_some(0),
        preset: Some(NodePreset {
            label: preset.clone(),
            path: Some(preset),
            value: current["value"].as_str().map(str::to_owned),
        }),
    }))
}

/// The cell for the selection last accepted since the browser was opened; once.
pub fn take_cell() -> Option<Snippet> {
    BROWSER.with_borrow_mut(|b| b.accepted.take())
}

pub fn open_node(instance: i32, project_loads: u64, node: NodeBrowser) -> Result<(), String> {
    BROWSER.with_borrow_mut(|browser| {
        browser.open(0, Kind::Patch, false, Some(node))?;
        browser.node_instance = Some((instance, project_loads));
        Ok(())
    })
}

/// Node browsing is driven by the GUI even when no REPL script is running.
pub fn poll_node() -> Option<((i32, u64), NodeBrowser, Vec<Event>)> {
    BROWSER.with_borrow_mut(|browser| {
        let instance = browser.node_instance?;
        let link = browser.link.as_mut()?;
        let events = link.poll();
        if events.is_empty() {
            return None;
        }
        let node = link.node.clone()?;
        for event in &events {
            match event {
                Event::Hidden(target) if node.matches_target(*target) => {
                    browser.node_instance = None;
                }
                Event::Closed(error) => {
                    let error = error.clone().or_else(|| {
                        browser
                            .node_instance
                            .is_some()
                            .then(|| t("patch_browse_01").to_owned())
                    });
                    browser.node_instance = None;
                    browser.link = None;
                    return Some((instance, node, vec![Event::Closed(error)]));
                }
                _ => {}
            }
        }
        Some((instance, node, events))
    })
}

pub fn answer_node(result: Result<(), String>) -> Result<(), String> {
    BROWSER.with_borrow_mut(|browser| browser.answer(result))
}

pub fn move_node(request: usize, instance: i32, plugin: &crate::host::PluginKey) {
    BROWSER.with_borrow_mut(|browser| {
        let Some(node) = browser.link.as_mut().and_then(|link| link.node.as_mut()) else {
            return;
        };
        if node.request == request {
            node.plugin = plugin.clone();
            if let Some((active, _)) = &mut browser.node_instance {
                *active = instance;
            }
        }
    });
}

impl Browser {
    fn open(
        &mut self,
        track: i64,
        kind: Kind,
        cell: bool,
        node: Option<NodeBrowser>,
    ) -> Result<(), String> {
        self.track = track;
        self.cell = cell;
        self.offered = None;
        self.accepted = None;
        self.node_instance = None;
        if let Some(link) = self.link.as_mut() {
            // Anything left from an earlier browse that ended early is stale.
            let mut gone = false;
            for event in link.poll() {
                match event {
                    Event::Selected(_) => {
                        gone |= link.answer(Err(t("patch_browse_01").into())).is_err()
                    }
                    Event::Hidden(_) => {}
                    Event::Closed(_) => gone = true,
                }
            }
            link.kind = kind;
            link.node = node.clone();
            if !gone && link.show().is_ok() {
                return Ok(());
            }
            self.link = None;
        }
        let mut link = (self.start)()?;
        link.kind = kind;
        link.node = node;
        self.link = Some(link);
        Ok(())
    }

    fn poll(&mut self) -> Vec<Value> {
        let Some(link) = self.link.as_mut().filter(|_| self.node_instance.is_none()) else {
            return vec![json!({"kind":"closed","error":t("patch_browse_01")})];
        };
        let (kind, cell) = (link.kind, self.cell.then_some(self.track));
        let mut events = Vec::new();
        for event in link.poll() {
            match event {
                Event::Selected(selected) if !link.browses(selected.target) => {
                    if let Err(error) = link.answer(Err(t("patch_browse_01").into())) {
                        self.link = None;
                        events.push(json!({"kind":"closed","error":error}));
                        return events;
                    }
                }
                Event::Selected(selected) => match offer(kind, cell, &selected) {
                    Ok((snippet, file)) => {
                        self.offered = snippet;
                        events.push(json!({"kind":"selected","format":selected.plugin.format,
                            "pluginId":selected.plugin.id,"plugin":selected.plugin.name,
                            "patch":selected.preset_name,"stateFile":file}));
                    }
                    // The player shows the error; the script never sees this selection.
                    Err(error) => {
                        if let Err(error) = link.answer(Err(error)) {
                            self.link = None;
                            events.push(json!({"kind":"closed","error":error}));
                            return events;
                        }
                    }
                },
                Event::Hidden(target) if link.browses(target) => {
                    events.push(json!({"kind":"closed","error":null}));
                }
                Event::Hidden(_) => {}
                Event::Closed(error) => {
                    self.link = None;
                    events.push(json!({"kind":"closed","error":error}));
                    return events;
                }
            }
        }
        events
    }

    fn answer(&mut self, result: Result<(), String>) -> Result<(), String> {
        let offered = self.offered.take();
        let accepted = result.is_ok();
        let link = self.link.as_mut().ok_or_else(|| t("patch_browse_01"))?;
        if let Err(error) = link.answer(result) {
            self.link = None;
            return Err(error);
        }
        if accepted {
            self.accepted = offered.or(self.accepted.take());
        }
        Ok(())
    }
}

/// The cell for the selection on `track`, when one is wanted, and its state file.
fn offer(
    kind: Kind,
    track: Option<i64>,
    selected: &Selected,
) -> Result<(Option<Snippet>, PathBuf), String> {
    let snippet = match (track, kind) {
        (None, _) => None,
        (Some(track), Kind::Patch | Kind::Kit) => Some(crate::patch_cell::snippet(selected, track)),
        (Some(track), Kind::Effect) => Some(crate::patch_cell::effect(selected, track)?),
    };
    Ok((snippet, state_file(selected)?))
}

/// The selection's state, copied out of the player's shared memory, which the
/// player frees once it has the answer.
pub(crate) fn state_file(selected: &Selected) -> Result<PathBuf, String> {
    let bytes = resident_ipc::read_state(&selected.state).map_err(|e| e.to_string())?;
    let path = std::env::temp_dir()
        .join("repl-plugin-player")
        .join(format!("patch-audition-{}.bin", std::process::id()));
    std::fs::create_dir_all(path.parent().expect("joined")).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
#[path = "patch_browse_tests.rs"]
mod tests;
