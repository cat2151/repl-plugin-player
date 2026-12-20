//! `render.take`: the track render that `uapmd_host.dll` finished, into a buffer.
//! `render.heard`: whether the render running now sounds at the first Note On.
use super::{slice, wav, with};
use serde_json::{Value, json};
use std::sync::Mutex;

/// `repl_track_render_channel(channel, &channels, &frames, &rate)` of `uapmd_host.dll`.
pub type Channel = unsafe extern "C" fn(u32, *mut u32, *mut u64, *mut i32) -> *const f32;

static CHANNEL: Mutex<Option<Channel>> = Mutex::new(None);

pub fn connect(channel: Channel) {
    *CHANNEL.lock().expect("not poisoned") = Some(channel);
}

pub fn disconnect() {
    *CHANNEL.lock().expect("not poisoned") = None;
}

/// The finished render, or the frames rendered so far while one runs.
fn rendered() -> Result<wav::Audio, String> {
    let channel = CHANNEL
        .lock()
        .map_err(|e| e.to_string())?
        .ok_or("The track render is not connected")?;
    let (mut count, mut frames, mut rate) = (0_u32, 0_u64, 0_i32);
    let mut channels = Vec::new();
    loop {
        let data = unsafe { channel(channels.len() as u32, &mut count, &mut frames, &mut rate) };
        if data.is_null() {
            break;
        }
        // The host keeps the render until the next one begins, on this same thread.
        channels.push(unsafe { std::slice::from_raw_parts(data, frames as usize) }.to_vec());
    }
    if channels.is_empty() || rate <= 0 {
        return Err("No finished track render".into());
    }
    Ok(wav::Audio {
        rate: rate as u32,
        channels,
    })
}

/// The frames of 20 ms, the span from the first Note On that must sound.
fn audible_frames(audio: &wav::Audio) -> usize {
    audio.rate as usize / 50
}

/// Whether any channel leaves zero within 20 ms of `start`.
pub(crate) fn audible_from(audio: &wav::Audio, start: u64) -> bool {
    let start = start as usize;
    let end = (start + audible_frames(audio)).min(audio.frames());
    start < end
        && audio
            .channels
            .iter()
            .any(|channel| channel[start..end].iter().any(|&s| s != 0.0))
}

/// The first Note On of the SMF buffer `midi`, in frames at `rate`.
fn first_note_on(midi: &str, rate: u32) -> Result<u64, String> {
    let smf = with(|store| store.get(midi))?;
    let first = slice::note_on_samples(&smf, rate)?;
    first
        .first()
        .copied()
        .ok_or_else(|| format!("{midi} has no Note On"))
}

/// Puts the finished render into `output`. With `midi`, a render silent for 20 ms from
/// that SMF's first Note On is not put and comes back `audible:false`, for a plugin
/// that is still loading to be rendered again.
pub fn take(output: &str, midi: Option<&str>) -> Result<Value, String> {
    let audio = rendered()?;
    let audible = match midi {
        None => true,
        Some(midi) => audible_from(&audio, first_note_on(midi, audio.rate)?),
    };
    if audible {
        let bytes = wav::encode(&audio, 0, audio.frames())?;
        with(|store| store.put(output, bytes))?;
    }
    Ok(json!({"audible":audible,"frames":audio.frames(),
        "channels":audio.channels.len(),"sampleRate":audio.rate}))
}

/// While a render runs: null until it has passed 20 ms from the SMF buffer `midi`'s first
/// Note On, then whether those 20 ms sound, so that a silent render can stop there.
pub fn heard(midi: &str) -> Result<Value, String> {
    let Ok(audio) = rendered() else {
        // Nothing rendered yet.
        return Ok(Value::Null);
    };
    let first = first_note_on(midi, audio.rate)?;
    if (audio.frames() as u64) < first + audible_frames(&audio) as u64 {
        return Ok(Value::Null);
    }
    Ok(json!(audible_from(&audio, first)))
}
