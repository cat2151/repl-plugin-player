//! `keybinds.toml`: the keys of each [`Command`]. Read once by [`load`] at startup; an
//! invalid or missing entry keeps the embedded keys and is reported as a message.
use crate::resources::Source;
use eframe::egui::{self, Event, Key, Modifiers};
use std::sync::OnceLock;

mod command;
mod layout;
mod scope;
pub use command::Command;
#[cfg(all(windows, test))]
pub(crate) use layout::layout_character;
use scope::Scope;
mod scripts;
pub use scripts::{dispatch, script_request, take_script_presses, SCRIPT_SCOPE};

static SOURCE: Source = Source::new("keybinds.toml", include_str!("../keybinds.toml"));
static KEYBINDS: OnceLock<Keybinds> = OnceLock::new();

/// One or more keys, each with its modifiers.
#[derive(Debug, Clone, PartialEq)]
struct Binding {
    keys: Vec<(Key, Modifiers)>,
    /// As written in the file, several keys joined by ` / `; the help page shows it.
    text: String,
}

impl Binding {
    fn shares_a_key(&self, other: &Self) -> bool {
        self.keys.iter().any(|key| other.keys.contains(key))
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Keybinds {
    /// Indexed by `Command as usize`.
    bindings: Vec<Binding>,
    /// `[scripts]`: a key and the `include` path it runs, in the file's order.
    scripts: Vec<(Binding, String)>,
}

impl Keybinds {
    /// The command with a key of `binding`. A script key listens everywhere, so it meets
    /// every command.
    fn command_of(&self, binding: &Binding) -> Option<Command> {
        Command::ALL
            .into_iter()
            .zip(&self.bindings)
            .find(|(_, other)| other.shares_a_key(binding))
            .map(|(command, _)| command)
    }
}

/// Reads the file once; later calls keep the first result and report nothing.
pub fn load() -> Vec<String> {
    let mut errors = Vec::new();
    KEYBINDS.get_or_init(|| {
        let (keybinds, found) = read();
        errors = found;
        keybinds
    });
    errors
}

fn read() -> (Keybinds, Vec<String>) {
    match SOURCE.text() {
        Ok(text) => parse(text),
        Err(error) => (embedded(), vec![read_error(error)]),
    }
}

#[cfg(test)]
thread_local! {
    static TEST_KEYBINDS: std::cell::Cell<Option<&'static Keybinds>> =
        const { std::cell::Cell::new(None) };
}

fn get() -> &'static Keybinds {
    #[cfg(test)]
    if let Some(keybinds) = TEST_KEYBINDS.get() {
        return keybinds;
    }
    KEYBINDS.get_or_init(|| read().0)
}

/// Runs `body` on this thread with the keys of the embedded file after replacing `from`
/// with `to`, as if `keybinds.toml` were edited so before startup.
#[cfg(test)]
pub(crate) fn with_replaced<R>(from: &str, to: &str, body: impl FnOnce() -> R) -> R {
    let embedded = SOURCE.embedded();
    assert!(embedded.contains(from), "{from:?} is in keybinds.toml");
    let (keybinds, errors) = parse(&embedded.replace(from, to));
    assert!(errors.is_empty(), "{errors:?}");
    let previous = TEST_KEYBINDS.replace(Some(Box::leak(Box::new(keybinds))));
    let result = body();
    TEST_KEYBINDS.set(previous);
    result
}

/// The keys as written in `keybinds.toml`.
pub fn text(command: Command) -> &'static str {
    &get().bindings[command as usize].text
}

/// When a press is one of `command`'s keys, the modifiers held beyond it: none, or Shift
/// added to a key written without it.
pub fn extra_modifiers(
    command: Command,
    key: Key,
    physical_key: Option<Key>,
    modifiers: Modifiers,
) -> Option<Modifiers> {
    binding_extra(
        &get().bindings[command as usize],
        key,
        physical_key,
        modifiers,
    )
}

/// The exact match wins over one with Shift added, so `J` and `Shift+J` stay apart.
fn binding_extra(
    binding: &Binding,
    key: Key,
    physical_key: Option<Key>,
    modifiers: Modifiers,
) -> Option<Modifiers> {
    let pressed = layout::logical(key, physical_key)?;
    let unshifted = Modifiers {
        shift: false,
        ..modifiers
    };
    let bound = binding.keys.iter().filter(|(bound, _)| *bound == pressed);
    let mut found = None;
    for &(_, wanted) in bound {
        if modifiers.matches_exact(wanted) {
            return Some(Modifiers::NONE);
        }
        if modifiers.shift && !wanted.shift && unshifted.matches_exact(wanted) {
            found = Some(Modifiers::SHIFT);
        }
    }
    found
}

/// Consumes the presses of `command`'s keys, and the text those keys would type.
pub fn consume(input: &mut egui::InputState, command: Command) -> bool {
    consume_with(input, command, false)
}

/// [`consume`], also taking the keys with Shift added.
pub fn consume_or_shifted(input: &mut egui::InputState, command: Command) -> bool {
    consume_with(input, command, true)
}

fn consume_with(input: &mut egui::InputState, command: Command, shifted: bool) -> bool {
    take(input, command, |extra, _| shifted || extra.is_none()) > 0
}

/// Consumes the exact presses of `command`'s keys and counts them; a key held down counts
/// each repeat only with `repeat`.
pub fn presses(input: &mut egui::InputState, command: Command, repeat: bool) -> usize {
    let mut counted = 0;
    let taken = take(input, command, |extra, repeated| {
        if extra.is_none() && (repeat || !repeated) {
            counted += 1;
        }
        extra.is_none()
    });
    debug_assert!(counted <= taken);
    counted
}

/// Consumes the exact presses of `commands`' keys, a key held down counting each repeat;
/// returns their commands in the order pressed.
pub fn presses_in_order(input: &mut egui::InputState, commands: &[Command]) -> Vec<Command> {
    let bindings = &get().bindings;
    let mut found = Vec::new();
    let mut typed = Vec::new();
    input.events.retain(|event| {
        let Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: true,
            ..
        } = event
        else {
            return true;
        };
        let exact = |command: &&Command| {
            let binding = &bindings[**command as usize];
            binding_extra(binding, *key, *physical_key, *modifiers) == Some(Modifiers::NONE)
        };
        let Some(&command) = commands.iter().find(exact) else {
            return true;
        };
        found.push(command);
        typed.push(*key);
        false
    });
    for &key in &typed {
        drop_typed(input, key);
    }
    found
}

/// Removes the presses `wanted` accepts (given the extra modifiers and whether it repeats),
/// and the text their keys would type; returns how many were removed.
fn take(
    input: &mut egui::InputState,
    command: Command,
    mut wanted: impl FnMut(Modifiers, bool) -> bool,
) -> usize {
    let binding = &get().bindings[command as usize];
    let mut typed = Vec::new();
    input.events.retain(|event| {
        let Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: true,
            repeat,
        } = event
        else {
            return true;
        };
        let matched = binding_extra(binding, *key, *physical_key, *modifiers)
            .is_some_and(|extra| wanted(extra, *repeat));
        if matched {
            typed.push(*key);
        }
        !matched
    });
    for &key in &typed {
        drop_typed(input, key);
    }
    typed.len()
}

/// Removes the text that pressing `key` would type.
fn drop_typed(input: &mut egui::InputState, key: Key) {
    let typed = key.symbol_or_name();
    input
        .events
        .retain(|event| !matches!(event, Event::Text(text) if text == typed));
}

fn embedded() -> Keybinds {
    let (keybinds, errors) = parse(SOURCE.embedded());
    assert!(errors.is_empty(), "embedded keybinds.toml: {errors:?}");
    keybinds
}

fn read_error(error: impl ToString) -> String {
    crate::i18n::render("keybinds_read_error", &[("error", error.to_string())])
}

/// A key as `"F1"`, or several as `["J", "ArrowDown"]`.
fn value_binding(value: &toml::Value) -> Option<Binding> {
    match value {
        toml::Value::String(text) => binding(text),
        toml::Value::Array(items) if !items.is_empty() => {
            let parts = items
                .iter()
                .map(|item| item.as_str().and_then(binding))
                .collect::<Option<Vec<_>>>()?;
            Some(Binding {
                keys: parts.iter().flat_map(|part| part.keys.clone()).collect(),
                text: (parts.iter().map(|part| part.text.as_str()))
                    .collect::<Vec<_>>()
                    .join(" / "),
            })
        }
        _ => None,
    }
}

fn parse(text: &str) -> (Keybinds, Vec<String>) {
    let mut errors = Vec::new();
    let table: toml::Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(error) => return (embedded(), vec![read_error(error)]),
    };
    let unknown = |name: String| crate::i18n::render("keybinds_unknown", &[("command", name)]);
    for (name, value) in &table {
        if name == scripts::TABLE {
            continue;
        }
        let Some(commands) = value
            .as_table()
            .filter(|_| Scope::TABLES.contains(&&**name))
        else {
            errors.push(unknown(name.clone()));
            continue;
        };
        for key in commands.keys() {
            let known =
                |command: &Command| command.scope().table() == name && command.name() == key;
            if !Command::ALL.iter().any(known) {
                errors.push(unknown(format!("[{name}] {key}")));
            }
        }
    }
    let mut fallback = None;
    let mut bindings = Vec::new();
    for command in Command::ALL {
        let name = command.name();
        let value = table
            .get(command.scope().table())
            .and_then(|commands| commands.get(name));
        match value.and_then(value_binding) {
            Some(binding) => bindings.push(binding),
            None => {
                let default =
                    fallback.get_or_insert_with(embedded).bindings[command as usize].clone();
                let written = value.map_or_else(|| "\"\"".into(), ToString::to_string);
                errors.push(crate::i18n::render(
                    "keybinds_invalid",
                    &[
                        ("command", name.into()),
                        ("keys", written),
                        ("default", default.text.clone()),
                    ],
                ));
                bindings.push(default);
            }
        }
    }
    for (index, first) in bindings.iter().enumerate() {
        for (second, other) in Command::ALL.iter().zip(&bindings).skip(index + 1) {
            if first.shares_a_key(other) && Command::ALL[index].scope().overlaps(second.scope()) {
                errors.push(crate::i18n::render(
                    "keybinds_duplicate",
                    &[
                        ("first", Command::ALL[index].name().into()),
                        ("second", second.name().into()),
                        ("keys", first.text.clone()),
                    ],
                ));
            }
        }
    }
    let mut keybinds = Keybinds {
        bindings,
        scripts: Vec::new(),
    };
    keybinds.scripts = scripts::parse(&keybinds, table.get(scripts::TABLE), &mut errors);
    (keybinds, errors)
}

/// The press or release of `text`'s key with its modifiers, as egui on Windows
/// sends it (Ctrl also sets `command`).
pub(crate) fn key_event(text: &str, pressed: bool) -> Option<Event> {
    let (key, modifiers) = binding(text)?.keys[0];
    Some(Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers {
            command: modifiers.ctrl,
            ..modifiers
        },
    })
}

/// `Ctrl+Shift+P`, `F1`, `Ctrl++`: modifiers then one egui key name, joined by `+`.
fn binding(text: &str) -> Option<Binding> {
    let (prefix, name) = match text.strip_suffix("++") {
        Some(prefix) => (prefix, "+"),
        None if text == "+" => ("", "+"),
        None => text.rsplit_once('+').unwrap_or(("", text)),
    };
    let key = Key::from_name(name)?;
    let mut modifiers = Modifiers::NONE;
    for part in prefix.split('+').filter(|_| !prefix.is_empty()) {
        match part {
            "Ctrl" => modifiers.ctrl = true,
            "Shift" => modifiers.shift = true,
            "Alt" => modifiers.alt = true,
            _ => return None,
        }
    }
    Some(Binding {
        keys: vec![(key, modifiers)],
        text: text.into(),
    })
}

#[cfg(test)]
mod tests;
