//! The sung phrases of the timeline: which generated VOICEVOX clips are heard, whether a
//! note is sung at the playhead, and who sings each track's input.
use repl_extension_api::tracks::{Track, Tracks};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The `.singing.json` the app writes beside each generated phrase.
#[derive(Deserialize)]
pub(in crate::mascot) struct Singing {
    pub character: String,
    /// Seconds of the phrase in which a note is sung, in order.
    pub intervals: Vec<(f64, f64)>,
}

impl Singing {
    fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path.with_extension("singing.json")).ok()?).ok()
    }

    pub(super) fn at(&self, seconds: f64) -> bool {
        let next = self.intervals.partition_point(|(_, end)| *end <= seconds);
        self.intervals
            .get(next)
            .is_some_and(|(start, _)| *start <= seconds)
    }
}

/// A phrase the app generated: `generated-voicevox/<hash>/VOICEVOX.wav`.
fn is_generated(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("VOICEVOX.wav"))
        && path
            .ancestors()
            .nth(2)
            .and_then(Path::file_name)
            .is_some_and(|name| name.eq_ignore_ascii_case("generated-voicevox"))
}

pub(in crate::mascot) type Cache = Arc<Mutex<HashMap<PathBuf, Option<Singing>>>>;

pub(super) fn load(cache: &Cache, path: PathBuf) {
    let cached = cache.lock().unwrap().contains_key(&path);
    if cached {
        return;
    }
    // The app's thread also reads this cache. Release the lock during file I/O.
    let singing = Singing::read(&path);
    cache.lock().unwrap().insert(path, singing);
}

pub(super) fn paths(tracks: &Tracks) -> Vec<PathBuf> {
    (tracks.tracks.iter())
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.audio.as_ref())
        .filter(|audio| is_generated(&audio.path))
        .map(|audio| audio.path.clone())
        .collect()
}

pub(super) fn at_playhead(tracks: &Tracks) -> Vec<(PathBuf, f64)> {
    let playhead = tracks.read_playhead;
    (tracks.tracks.iter())
        .filter(|track| track.admitted_to_mix)
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.muted && (clip.start..clip.end).contains(&playhead))
        .filter_map(|clip| clip.audio.as_ref())
        .filter(|audio| is_generated(&audio.path))
        .map(|audio| (audio.path.clone(), audio.read_seconds))
        .collect()
}

/// The single singer of each track's relevant clips, by track id: the clip at the
/// playhead while playing, every clip while stopped.
pub(in crate::mascot) fn input_singers(tracks: &Tracks, cache: &Cache) -> HashMap<String, String> {
    let voices = cache.lock().unwrap();
    let playhead = tracks.playing.then_some(tracks.read_playhead);
    (tracks.tracks.iter())
        .filter(|track| !track.id.is_empty())
        .filter_map(|track| {
            let singer = input_singer(track, playhead, |path| {
                voices
                    .get(path)?
                    .as_ref()
                    .map(|voice| voice.character.as_str())
            })?;
            Some((track.id.clone(), singer.to_owned()))
        })
        .collect()
}

fn input_singer<'a>(
    track: &Track,
    playhead: Option<f64>,
    singer: impl Fn(&Path) -> Option<&'a str>,
) -> Option<&'a str> {
    let mut paths = (track.clips.iter())
        .filter(|clip| {
            !clip.muted && playhead.is_none_or(|beat| (clip.start..clip.end).contains(&beat))
        })
        .map(|clip| clip.audio.as_ref().map(|audio| audio.path.as_path()));
    let name = singer(paths.next()??)?;
    paths
        .all(|path| path.and_then(&singer) == Some(name))
        .then_some(name)
}
