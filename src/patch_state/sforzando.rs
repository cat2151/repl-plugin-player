//! sforzando state that plays an sfz file outside ARIA's banks.
//!
//! The state is `CEGP`, the XML's length as u32 LE, then the zlib-compressed AriaSave
//! XML. Slot 0 names the sfz by its absolute path with `/` separators and without
//! `bankId`/`version` (a bank reference makes sforzando look the name up in its
//! banks and drop the slot). Streaming is off, so a render faster than realtime does
//! not outrun the disk streaming of long samples.
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{Read, Write};
use std::path::Path;
use xmltree::{Element, XMLNode};

const MAGIC: &[u8; 4] = b"CEGP";

/// `sfzState`: a state file of `state` (hex, as `repl.test.pluginState` gives it) playing `sfz`.
pub(crate) fn state_file(state: &str, sfz: &Path) -> Result<std::path::PathBuf, String> {
    let state = (0..state.len())
        .step_by(2)
        .map(|i| {
            state
                .get(i..i + 2)
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        })
        .collect::<Option<Vec<u8>>>()
        .ok_or("Expected the state as hex")?;
    let stem = sfz.file_stem().and_then(|s| s.to_str()).unwrap_or("sfz");
    super::write(&format!("sforzando-{stem}.state"), &with_sfz(&state, sfz)?)
}

/// `state` (a sforzando state, as the plugin saves it) playing `sfz` in Slot 0.
pub(crate) fn with_sfz(state: &[u8], sfz: &Path) -> Result<Vec<u8>, String> {
    let body = state
        .strip_prefix(MAGIC)
        .filter(|body| body.len() >= 4)
        .ok_or("Not a sforzando state")?;
    let mut xml = Vec::new();
    ZlibDecoder::new(&body[4..])
        .read_to_end(&mut xml)
        .map_err(|e| e.to_string())?;
    let mut root = Element::parse(xml.as_slice()).map_err(|e| e.to_string())?;
    let settings = root
        .get_mut_child("Settings")
        .ok_or("sforzando state has no Settings")?;
    settings.attributes.insert("streaming".into(), "0".into());
    let name = sfz
        .to_str()
        .ok_or("The sfz path is not Unicode")?
        .replace('\\', "/");
    let slot = root.children.iter_mut().find_map(|node| match node {
        XMLNode::Element(e)
            if e.name == "Slot" && e.attributes.get("id").is_some_and(|id| id == "0") =>
        {
            Some(e)
        }
        _ => None,
    });
    match slot {
        Some(slot) => {
            slot.attributes.insert("name".into(), name);
            slot.attributes.remove("bankId");
            slot.attributes.remove("version");
        }
        None => {
            let mut slot = Element::new("Slot");
            slot.attributes.insert("id".into(), "0".into());
            slot.attributes.insert("name".into(), name);
            let after = root
                .children
                .iter()
                .position(|n| matches!(n, XMLNode::Element(e) if e.name == "Settings"))
                .map_or(0, |i| i + 1);
            root.children.insert(after, XMLNode::Element(slot));
        }
    }
    let mut xml = Vec::new();
    root.write(&mut xml).map_err(|e| e.to_string())?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&xml).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;
    let length = u32::try_from(xml.len()).map_err(|e| e.to_string())?;
    Ok([MAGIC.as_slice(), &length.to_le_bytes(), &compressed].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(xml: &str) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(xml.as_bytes()).unwrap();
        let length = (xml.len() as u32).to_le_bytes();
        [MAGIC.as_slice(), &length, &encoder.finish().unwrap()].concat()
    }

    fn xml(state: &[u8]) -> Element {
        let length = u32::from_le_bytes(state[4..8].try_into().unwrap()) as usize;
        let mut xml = Vec::new();
        ZlibDecoder::new(&state[8..]).read_to_end(&mut xml).unwrap();
        assert_eq!(xml.len(), length);
        Element::parse(xml.as_slice()).unwrap()
    }

    #[test]
    fn a_bank_slot_points_at_the_sfz_file() {
        let made = with_sfz(
            &state(r#"<AriaSave><Settings streaming="32"/><Slot id="0" name="A/B" bankId="3" version="1" poly="32"><Main id="0" value="1"/></Slot></AriaSave>"#),
            Path::new(r"D:\x\chop.sfz"),
        )
        .unwrap();
        let root = xml(&made);
        assert_eq!(
            root.get_child("Settings").unwrap().attributes["streaming"],
            "0"
        );
        let slot = root.get_child("Slot").unwrap();
        assert_eq!(slot.attributes["name"], "D:/x/chop.sfz");
        assert!(
            !slot.attributes.contains_key("bankId") && !slot.attributes.contains_key("version")
        );
        assert_eq!(slot.attributes["poly"], "32");
        assert!(slot.get_child("Main").is_some());
    }

    #[test]
    fn an_empty_state_gets_slot_zero_after_settings() {
        let made = with_sfz(
            &state(r#"<AriaSave><Settings streaming="32"/><EffectSlot id="0"/><GUI/></AriaSave>"#),
            Path::new("D:/x/chop.sfz"),
        )
        .unwrap();
        let names: Vec<_> = xml(&made)
            .children
            .iter()
            .filter_map(|n| n.as_element().map(|e| e.name.clone()))
            .collect();
        assert_eq!(names, ["Settings", "Slot", "EffectSlot", "GUI"]);
    }

    #[test]
    fn other_bytes_are_refused() {
        assert!(with_sfz(b"VC2!", Path::new("x.sfz")).is_err());
    }
}
