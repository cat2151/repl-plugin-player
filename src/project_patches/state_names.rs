use cmrt_core::{surge_fx_preset, tone3000_preset};
use xmltree::Element;

pub(super) enum Kind {
    Surge,
    SurgeEffects,
    Tone3000,
}

pub(super) fn preload() {
    std::thread::spawn(crate::patch_state::surge_fx::preload_names);
}

impl Kind {
    pub(super) fn of(plugin_id: &str) -> Option<Self> {
        match plugin_id {
            "org.surge-synth-team.surge-xt" | "ABCDEF019182FAEB566D624153675854" => {
                Some(Self::Surge)
            }
            crate::patch_state::surge_fx::PLUGIN_ID => Some(Self::SurgeEffects),
            tone3000_preset::TONE3000_PLUGIN_ID => Some(Self::Tone3000),
            _ => None,
        }
    }

    pub(super) fn describe(&self, bytes: &[u8]) -> (Option<String>, Vec<String>) {
        match self {
            Self::Surge => (surge_name(bytes), Vec::new()),
            Self::SurgeEffects => (effect_name(bytes), Vec::new()),
            Self::Tone3000 => tone3000_names(bytes),
        }
    }
}

fn surge_name(bytes: &[u8]) -> Option<String> {
    let header = bytes.get(..32)?;
    if !header.starts_with(b"sub3") {
        return None;
    }
    let length = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
    let xml = bytes.get(32..32usize.checked_add(length)?)?;
    let patch = Element::parse(xml.strip_suffix(b"\0").unwrap_or(xml)).ok()?;
    let metadata = &patch.get_child("meta")?.attributes;
    let name = metadata.get("name")?.trim();
    if name.is_empty() {
        return None;
    }
    let category = metadata
        .get("category")
        .map(|name| name.trim())
        .unwrap_or_default();
    Some(if category.is_empty() {
        name.into()
    } else {
        format!("{category} / {name}")
    })
}

fn effect_name(bytes: &[u8]) -> Option<String> {
    if let Some(name) = crate::patch_state::surge_fx::name_for_state(bytes) {
        return Some(name.to_owned());
    }
    let xml = surge_fx_preset::juce_xml::decode(bytes).ok()?;
    let report = surge_fx_preset::parse_state_xml(&xml).ok()?;
    let layout = surge_fx_preset::param_layout(report.fx_type).ok()??;
    Some(layout.display_name.clone())
}

fn tone3000_names(bytes: &[u8]) -> (Option<String>, Vec<String>) {
    let Ok(state) = tone3000_preset::parse_state(bytes) else {
        return (None, Vec::new());
    };
    let label = state
        .property_string("activePresetName")
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let mut details = Vec::new();
    if let Some(chain) = state.child("ChainSnapshot") {
        for side in ["ChainBlocks", "RightChainBlocks"] {
            if let Some(blocks) = chain.child(side) {
                details.extend(blocks.children.iter().filter_map(|block| {
                    let kind = match block.property_string("type")? {
                        "nam" => "NAM",
                        "ir" => "IR",
                        _ => return None,
                    };
                    let data: serde_json::Value =
                        serde_json::from_str(block.property_string("toneJson")?).ok()?;
                    let title = data["title"].as_str()?.trim();
                    (!title.is_empty()).then(|| format!("{kind} {title}"))
                }));
            }
        }
    }
    (label, details)
}
