//! The editing SMF that cat-smf-editor bundles in its `.uapmdz` exports, and
//! whether the timeline's MIDI clips still hold what that SMF was exported with.
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fmt::Write, fs::File, io::Read};

mod song;

const SMF: &str = "extensions/org.cat2151.cat-smf-editor.source/source.mid";
const META: &str = "extensions/org.cat2151.cat-smf-editor.source/source.json";
const SCHEMA: u64 = 1;
const MAX_ENTRY: u64 = 64 * 1024 * 1024;

/// One MIDI clip of a timeline track, as `uapmd.timeline.getClipUmpEvents` gives it.
#[derive(Deserialize)]
struct Clip {
    track: usize,
    position_samples: i64,
    tick_resolution: u32,
    /// `[tick, word...]` per UMP message.
    events: Vec<Vec<u64>>,
}

/// `{status: "none"}` when the archive carries no editing SMF (or is not an
/// archive), otherwise `"current"` or `"stale"` with the SMF's sha256. A current one
/// also has its patterns and Song as `song`, in the shape `repl.patternSong.replace`
/// takes on the project tracks `input.tracks` (track ids), or why they are not restored
/// as `song_error`, plus the singing scores and the original project track count.
pub(crate) fn status(input: &Value) -> Result<Value, String> {
    let none = Ok(json!({"status": "none"}));
    let Some(path) = input["filepath"].as_str().filter(|p| !p.is_empty()) else {
        return none;
    };
    let mut clips: Vec<Clip> =
        serde_json::from_value(input["clips"].clone()).map_err(|e| format!("clips: {e}"))?;
    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return none;
    };
    let mut read = |name: &str| -> Result<Option<Vec<u8>>, String> {
        let Ok(entry) = archive.by_name(name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        entry
            .take(MAX_ENTRY + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{path}: {name}: {e}"))?;
        if bytes.len() as u64 > MAX_ENTRY {
            return Err(format!("{path}: {name}: too large"));
        }
        Ok(Some(bytes))
    };
    let (Some(smf), Some(meta)) = (read(SMF)?, read(META)?) else {
        return none;
    };
    let meta: Value = serde_json::from_slice(&meta).map_err(|e| format!("{path}: {META}: {e}"))?;
    if meta["version"].as_u64() != Some(SCHEMA) {
        return none;
    }
    let smf_sha256 = hex(&Sha256::digest(&smf));
    if meta["clips_sha256"].as_str() != Some(&clips_sha256(&mut clips)) {
        return Ok(json!({"status": "stale", "smf_sha256": smf_sha256}));
    }
    let track_ids: Vec<String> =
        serde_json::from_value(input["tracks"].clone()).map_err(|e| format!("tracks: {e}"))?;
    let restored = serde_json::from_value::<Vec<usize>>(meta["tracks"].clone())
        .map_err(|e| format!("{path}: {META}: tracks: {e}"))
        .and_then(|tracks| song::request(&smf, &tracks, &track_ids));
    let singers = meta["singers"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let source_track_count = meta["tracks"].as_array().map_or(0, Vec::len);
    let mut status = json!({
        "status": "current", "smf_sha256": smf_sha256,
        "singers": singers, "source_track_count": source_track_count,
    });
    match restored {
        Ok(song) => status["song"] = song,
        Err(error) => status["song_error"] = json!(error),
    }
    Ok(status)
}

/// Copies cat-smf-editor's `export::clips_sha256`: loaded events rather than
/// `clips/` files, because an unedited save rewrites `.mid` as `.midi2` under
/// new names and adds the clip name as Flex Data metadata text, left out here.
fn clips_sha256(clips: &mut [Clip]) -> String {
    clips.sort_by_key(|clip| (clip.track, clip.position_samples));
    let mut text = String::new();
    for clip in clips.iter() {
        let _ = writeln!(
            text,
            "clip {} {} {}",
            clip.track, clip.position_samples, clip.tick_resolution
        );
        for event in &clip.events {
            let Some((tick, words)) = event.split_first() else {
                continue;
            };
            let first = words.first().copied().unwrap_or_default();
            if first >> 28 == 0xd && (first >> 8) & 0xff == 1 {
                continue;
            }
            let _ = write!(text, "{tick}");
            for word in words {
                let _ = write!(text, " {word:08x}");
            }
            text.push('\n');
        }
    }
    hex(&Sha256::digest(text.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
