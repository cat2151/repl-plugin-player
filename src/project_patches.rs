//! Patch display metadata associated with persistent project node addresses.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

mod state_names;

const FILE: &str = "extensions/org.cat2151.cat-smf-editor.patch-references/patches.json";
const SCHEMA: u32 = 1;
const MAX_JSON: u64 = 8 * 1024 * 1024;
const MAX_STATE: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct Slot {
    track_index: i32,
    instance_id: i32,
    #[serde(flatten)]
    address: Address,
}

#[derive(Clone, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
struct Address {
    track_id: String,
    node_id: String,
    format: String,
    plugin_id: String,
}

#[derive(Deserialize, Serialize)]
struct Reference {
    #[serde(flatten)]
    address: Address,
    #[serde(flatten)]
    selection: Selection,
}

#[derive(Deserialize, Serialize)]
struct Archive {
    version: u32,
    patches: Vec<Reference>,
}

#[derive(Deserialize, Serialize)]
struct Selection {
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

#[derive(Default, Serialize)]
struct Display {
    #[serde(skip_serializing_if = "Option::is_none")]
    selection: Option<Selection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    details: Vec<String>,
}

pub(crate) fn preload() {
    state_names::preload();
}

pub(crate) fn save(input: &Value) -> Value {
    let slots: Vec<Slot> = serde_json::from_value(input["slots"].clone()).unwrap_or_default();
    let mut references = BTreeMap::new();
    for slot in slots {
        let selection = &input["patches"][slot.instance_id.to_string()];
        if let Ok(selection) = serde_json::from_value::<Selection>(selection.clone()) {
            if !slot.address.track_id.is_empty() && !selection.label.trim().is_empty() {
                references.insert(slot.address, selection);
            }
        }
    }
    if references.is_empty() {
        return Value::Null;
    }
    let patches = references
        .into_iter()
        .map(|(address, selection)| Reference { address, selection })
        .collect();
    json!(Archive {
        version: SCHEMA,
        patches
    })
}

pub(crate) fn load(input: &Value) -> Value {
    let Some(path) = input["filepath"]
        .as_str()
        .filter(|p| !p.is_empty())
        .map(Path::new)
    else {
        return json!({});
    };
    let Ok(path) = path.canonicalize() else {
        return json!({});
    };
    let Some(root) = path.parent() else {
        return json!({});
    };
    let slots: Vec<Slot> = serde_json::from_value(input["slots"].clone()).unwrap_or_default();
    let mut references = references(root);
    let project = read_json(&path).unwrap_or_default();
    let mut graphs = HashMap::new();
    let mut result = BTreeMap::new();
    for slot in slots {
        let selection = references.remove(&slot.address).flatten();
        let mut display = Display {
            selection,
            ..Display::default()
        };
        if let Some(kind) = state_names::Kind::of(&slot.address.plugin_id) {
            let graph = graphs.entry(slot.track_index).or_insert_with(|| {
                let track = if slot.track_index < 0 {
                    &project["master_track"]
                } else {
                    &project["tracks"][slot.track_index as usize]
                };
                track["graph"]["external_file"]
                    .as_str()
                    .and_then(|file| inside(root, file))
                    .and_then(|file| read_json(&file))
                    .unwrap_or_else(|| track["graph"].clone())
            });
            let state =
                state_path(root, graph, &slot.address).and_then(|path| read(&path, MAX_STATE));
            if let Some(state) = state {
                let (label, details) = kind.describe(&state);
                display.label = label;
                display.details = details;
            }
        }
        if display.selection.is_some() || display.label.is_some() || !display.details.is_empty() {
            result.insert(slot.instance_id, display);
        }
    }
    json!(result)
}

fn references(root: &Path) -> HashMap<Address, Option<Selection>> {
    let mut references = HashMap::new();
    let archive = inside(root, FILE)
        .and_then(|path| read(&path, MAX_JSON))
        .and_then(|bytes| serde_json::from_slice::<Archive>(&bytes).ok());
    if let Some(archive) = archive.filter(|archive| archive.version == SCHEMA) {
        for reference in archive.patches {
            if !reference.selection.label.trim().is_empty() {
                // An ambiguous address must never pick one of the competing names.
                let duplicate = references.contains_key(&reference.address);
                references.insert(
                    reference.address,
                    (!duplicate).then_some(reference.selection),
                );
            }
        }
    }
    references
}

fn state_path(root: &Path, graph: &Value, address: &Address) -> Option<PathBuf> {
    for (index, node) in graph["plugins"].as_array()?.iter().enumerate() {
        let positional = format!("plugin:{index}");
        let id = node["node_id"].as_str().unwrap_or(&positional);
        if id == address.node_id
            && node["format"] == address.format
            && node["plugin_id"] == address.plugin_id
        {
            return inside(root, node["state_file"].as_str()?);
        }
    }
    None
}

fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = PathBuf::from(relative.replace('\\', "/"));
    if relative.is_absolute() {
        return None;
    }
    let resolved = root.join(relative).canonicalize().ok()?;
    resolved.starts_with(root).then_some(resolved)
}

fn read(path: &Path, max: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&read(path, MAX_JSON)?).ok()
}
