use crate::timeline::projection::{Audio, Track, View};
use crate::voicevox::singing::{self, Singing};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) type Cache = Arc<Mutex<HashMap<PathBuf, Option<Singing>>>>;

pub(super) fn load(cache: &Cache, path: PathBuf) {
    let cached = cache.lock().unwrap().contains_key(&path);
    if cached {
        return;
    }
    // The editor also uses this cache to paint. Release the lock during file I/O.
    let singing = Singing::read(&path);
    cache.lock().unwrap().insert(path, singing);
}

pub(super) fn paths(view: &View) -> Vec<PathBuf> {
    view.tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.audio.as_ref())
        .filter(|audio| singing::is_generated(&audio.path))
        .map(|audio| audio.path.clone())
        .collect()
}

pub(super) fn at_playhead(view: &View) -> Vec<(PathBuf, f64)> {
    view.tracks
        .iter()
        .filter(|track| track.admitted_to_mix)
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.muted && (clip.start..clip.end).contains(&view.playhead))
        .filter_map(|clip| clip.audio.as_ref())
        .filter(|audio| singing::is_generated(&audio.path))
        .map(|audio| (audio.path.clone(), audio.source_seconds(view.playhead)))
        .collect()
}

pub(super) fn input_singers(view: &View, cache: &Cache) -> HashMap<String, String> {
    let voices = cache.lock().unwrap();
    view.tracks
        .iter()
        .filter(|track| !track.id.is_empty())
        .filter_map(|track| {
            let singer = input_singer(track, view.playing.then_some(view.playhead), |audio| {
                voices
                    .get(&audio.path)?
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
    singer: impl Fn(&Audio) -> Option<&'a str>,
) -> Option<&'a str> {
    let mut clips = track.clips.iter().filter(|clip| {
        !clip.muted && playhead.is_none_or(|beat| (clip.start..clip.end).contains(&beat))
    });
    let name = singer(clips.next()?.audio.as_ref()?)?;
    clips
        .all(|clip| clip.audio.as_ref().and_then(&singer) == Some(name))
        .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::projection::project;
    use serde_json::json;

    #[test]
    fn input_singer_requires_a_single_voice_in_the_relevant_clips() {
        let first = "X:/generated-voicevox/a/VOICEVOX.wav";
        let second = "X:/generated-voicevox/b/VOICEVOX.wav";
        let cache = Cache::default();
        for (path, character) in [(first, "ずんだもん"), (second, "四国めたん")] {
            cache.lock().unwrap().insert(
                path.into(),
                Some(Singing {
                    character: character.into(),
                    intervals: vec![],
                }),
            );
        }
        let mut data = json!({
            "sampleRate":48000, "state":{"tempo":120, "isPlaying":true,"playheadSamples":24000},
            "tracks":[{"trackIndex":0,"clips":[
                {"clipType":"audio","filepath":first,"positionSamples":0,"durationSamples":48000},
                {"clipType":"audio","filepath":second,"positionSamples":48000,"durationSamples":48000}
            ]}],
            "view":{"tracks":[{"trackId":"vocals","clips":[]}]}
        });
        let selected =
            |data: &serde_json::Value| input_singers(&project(data), &cache).remove("vocals");
        assert_eq!(selected(&data).as_deref(), Some("ずんだもん"));
        data["state"]["playheadSamples"] = json!(48000);
        assert_eq!(selected(&data).as_deref(), Some("四国めたん"));
        data["state"]["isPlaying"] = json!(false);
        assert_eq!(selected(&data), None);
        data["tracks"][0]["clips"][0]["muted"] = json!(true);
        assert_eq!(selected(&data).as_deref(), Some("四国めたん"));
        data["tracks"][0]["clips"][1]["filepath"] = json!("X:/recording.wav");
        assert_eq!(selected(&data), None);
    }
}
