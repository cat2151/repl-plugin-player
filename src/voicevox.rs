//! Render a VOICEVOX frame score to a persistent WAV off the control thread.
pub(crate) mod singing;
pub(crate) mod voices;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    io::Cursor,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

type Render = Result<PathBuf, String>;

thread_local! {
    static RENDER: RefCell<Option<Receiver<Render>>> = const { RefCell::new(None) };
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    if api == "voicevox.phrase" {
        use voicevox_voices::phrase;
        let text = input["input"].as_str().ok_or("Expected a phrase string")?;
        return Ok(phrase::split(text).map_or(Value::Null, |(melody, lyrics)| {
            json!({
                "melody": melody,
                "syllables": phrase::moras(lyrics),
                "isSinging": phrase::has_kana_suffix(text, lyrics),
            })
        }));
    }
    RENDER.with_borrow_mut(|render| match api {
        "voicevox.start" => {
            if render.is_some() {
                return Err("A VOICEVOX render is already in progress".into());
            }
            let integer = |key: &str| {
                let n = input[key]
                    .as_f64()
                    .ok_or_else(|| format!("Expected {key}"))?;
                if !(0.0..=f64::from(u32::MAX)).contains(&n) || n.fract() != 0.0 {
                    return Err(format!("Invalid {key}"));
                }
                Ok(n as u32)
            };
            let rate = integer("sampleRate")?;
            let query_speaker = integer("querySpeaker")?;
            let name = |key: &str| match &input[key] {
                Value::Null => Ok(None),
                Value::String(name) => Ok(Some(name.clone())),
                _ => Err(format!("Invalid {key}")),
            };
            let character = name("character")?;
            let style = name("style")?;
            let lead_frames = integer("leadFrames")?;
            let duration = integer("durationSamples")?;
            let score = json!({"notes": input["notes"]}).to_string();
            let (send, receive) = mpsc::channel();
            std::thread::Builder::new()
                .name("voicevox".into())
                .spawn(move || {
                    let _ = send.send(synthesize(
                        &score,
                        query_speaker,
                        Singer { character, style },
                        rate,
                        lead_frames,
                        duration,
                    ));
                })
                .map_err(|error| error.to_string())?;
            *render = Some(receive);
            Ok(Value::Null)
        }
        "voicevox.poll" => match render.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => Ok(Value::Null),
            Some(Ok(Ok(filepath))) => Ok(json!(filepath)),
            Some(Ok(Err(error))) => Err(error),
            Some(Err(TryRecvError::Disconnected)) => Err("VOICEVOX worker exited".into()),
        },
        "voicevox.finish" => {
            *render = None;
            Ok(Value::Null)
        }
        _ => Err(format!("Unknown VOICEVOX API: {api}")),
    })
}

pub fn close() {
    RENDER.with_borrow_mut(|render| *render = None);
}

pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_global(Some(timeout))
        .build()
        .new_agent()
}

/// The engine's URL, at the port cat-smf-editor's settings name.
pub(crate) fn engine() -> Result<String, String> {
    Ok(format!(
        "http://127.0.0.1:{}",
        crate::cat_smf_editor::voicevox_port()?
    ))
}

/// The engine's version, which also tells that it is running.
pub(crate) fn version(agent: &ureq::Agent, engine: &str) -> Result<String, String> {
    agent
        .get(format!("{engine}/version"))
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| format!("Start the VOICEVOX engine at {engine}: {error}"))
}

/// The names a phrase gave.
struct Singer {
    character: Option<String>,
    style: Option<String>,
}

fn synthesize(
    score: &str,
    query_speaker: u32,
    singer: Singer,
    rate: u32,
    lead_frames: u32,
    duration: u32,
) -> Render {
    let agent = agent(Duration::from_secs(60));
    let engine = engine()?;
    let version = version(&agent, &engine)?;
    let voice = voices::resolve(
        &voices::fetch(&agent, &engine)?,
        singer.character.as_deref(),
        singer.style.as_deref(),
    )?;
    let singer = voice.style_id;
    let identity = format!(
        "3/{version}/{query_speaker}/{singer}/{rate}/{lead_frames}/{duration}/{}/{score}",
        voice.name
    );
    let hash = format!("{:x}", Sha256::digest(identity.as_bytes()));
    let path = crate::resources::user_directory()?
        .join("generated-voicevox")
        .join(hash)
        .join("VOICEVOX.wav");
    if path.is_file() {
        return Ok(path);
    }

    let post = |endpoint: &str, speaker: u32, body: &str| {
        agent
            .post(format!("{engine}/{endpoint}?speaker={speaker}"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .and_then(|mut response| response.body_mut().read_to_vec())
            .map_err(|error| format!("VOICEVOX /{endpoint} (speaker {speaker}): {error}"))
    };
    let query = post("sing_frame_audio_query", query_speaker, score)?;
    let mut query: Value = serde_json::from_slice(&query).map_err(|error| error.to_string())?;
    let fields = query
        .as_object_mut()
        .ok_or("Invalid VOICEVOX frame query")?;
    fields.insert("outputSamplingRate".into(), json!(rate));
    fields.insert("outputStereo".into(), json!(true));
    let wav = post("frame_synthesis", singer, &query.to_string())?;
    let wav = phrase_wav(&wav, rate, lead_frames, duration)
        .map_err(|error| format!("VOICEVOX WAV: {error}"))?;
    singing::Singing::save(&path, voice.name, score, lead_frames)?;
    crate::resources::write_missing(&path, &wav)?;
    Ok(path)
}

fn phrase_wav(wav: &[u8], rate: u32, lead_frames: u32, duration: u32) -> Result<Vec<u8>, String> {
    let mut reader = hound::WavReader::new(Cursor::new(wav)).map_err(|error| error.to_string())?;
    let spec = reader.spec();
    if spec.sample_rate != rate || spec.channels != 2 || spec.bits_per_sample != 16 {
        return Err(format!("Expected {rate} Hz stereo PCM16, got {spec:?}"));
    }
    // cat-smf-editor starts reading at the first note's offset in the prerendered WAV.
    let lead = (f64::from(lead_frames) * 256.0 * f64::from(rate) / 24_000.0).round() as u32;
    if duration == 0 || reader.duration().saturating_sub(lead) < duration {
        return Err("Synthesis returned fewer samples than the phrase requires".into());
    }
    reader.seek(lead).map_err(|error| error.to_string())?;
    let mut output = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut output, spec).map_err(|error| error.to_string())?;
    for sample in reader
        .samples::<i16>()
        .take(duration as usize * usize::from(spec.channels))
    {
        writer
            .write_sample(sample.map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    }
    writer.finalize().map_err(|error| error.to_string())?;
    Ok(output.into_inner())
}

#[cfg(test)]
mod tests;
