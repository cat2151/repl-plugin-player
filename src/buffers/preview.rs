//! `repl.buffers.preview`: a WAV buffer added to the master output by the host's master
//! hook, so it sounds whether or not the transport plays, without touching the timeline.
use super::{wav, with};
use std::{ffi::c_void, sync::Mutex};

/// `repl_set_preview_callback` of `uapmd_host.dll` calls it on the audio thread with the
/// master's output channels, the block's frames and the device's rate.
pub type Mix = unsafe extern "C" fn(*const *mut c_void, usize, usize, f64, bool);

struct Playing {
    name: String,
    audio: wav::Audio,
    /// The next frame to add, in the buffer's frames.
    position: f64,
    /// Set by the audio thread at the end; the control thread drops the audio, so the
    /// audio thread never frees memory.
    done: bool,
}

static PLAYING: Mutex<Option<Playing>> = Mutex::new(None);

/// Plays the WAV buffer `name` from its start, in place of any preview playing now.
pub(crate) fn start(name: &str) -> Result<(), String> {
    let bytes = with(|store| store.get(name))?;
    let audio = wav::decode(&bytes).map_err(|e| format!("{name}: {e}"))?;
    play(name, audio);
    Ok(())
}

fn play(name: &str, audio: wav::Audio) {
    let playing = Playing {
        name: name.to_owned(),
        done: audio.frames() == 0,
        audio,
        position: 0.0,
    };
    let previous = PLAYING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(playing);
    drop(previous);
}

/// Ends the preview playing now, if any.
pub(crate) fn stop() {
    let previous = PLAYING.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(previous);
}

/// The buffer playing now, if any.
pub(crate) fn previewing() -> Option<String> {
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    if playing.as_ref().is_some_and(|p| p.done) {
        let finished = playing.take();
        drop(playing);
        drop(finished);
        return None;
    }
    playing.as_ref().map(|p| p.name.clone())
}

/// Adds the next `frames` of the preview to the first two of `channels` output buffers
/// (`f64` when `doubles`), resampled linearly from the buffer's rate to `rate`. A mono
/// buffer goes to both.
///
/// # Safety
/// `output` points to `channels` buffers of `frames` samples each.
pub unsafe extern "C" fn mix(
    output: *const *mut c_void,
    channels: usize,
    frames: usize,
    rate: f64,
    doubles: bool,
) {
    unsafe {
        // The control thread holds the lock only to swap the preview; a block that meets it
        // skips the preview rather than wait.
        let Ok(mut guard) = PLAYING.try_lock() else {
            return;
        };
        let Some(playing) = guard.as_mut().filter(|p| !p.done) else {
            return;
        };
        let source = &playing.audio;
        let length = source.frames();
        let step = if rate > 0.0 {
            f64::from(source.rate) / rate
        } else {
            1.0
        };
        let outputs = channels.min(2);
        for frame in 0..frames {
            let index = playing.position as usize;
            if index >= length {
                playing.done = true;
                break;
            }
            let next = (index + 1).min(length - 1);
            let fraction = (playing.position - index as f64) as f32;
            for channel in 0..outputs {
                let samples = &source.channels[channel.min(source.channels.len() - 1)];
                let value = samples[index] + (samples[next] - samples[index]) * fraction;
                let buffer = *output.add(channel);
                if doubles {
                    *buffer.cast::<f64>().add(frame) += f64::from(value);
                } else {
                    *buffer.cast::<f32>().add(frame) += value;
                }
            }
            playing.position += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(channels: &mut [Vec<f32>], rate: f64) {
        let pointers: Vec<*mut c_void> =
            channels.iter_mut().map(|c| c.as_mut_ptr().cast()).collect();
        unsafe {
            mix(
                pointers.as_ptr(),
                pointers.len(),
                channels[0].len(),
                rate,
                false,
            )
        };
    }

    #[test]
    fn a_preview_adds_to_the_master_until_its_end_at_the_device_rate() {
        let left: Vec<f32> = (0..6).map(|f| f as f32).collect();
        let right = left.iter().map(|s| -s).collect();
        play(
            "a.wav",
            wav::Audio {
                rate: 1000,
                channels: vec![left, right],
            },
        );
        assert_eq!(previewing().as_deref(), Some("a.wav"));
        // Three channels at twice the rate: the third is left alone, the mix is added.
        let mut output = vec![vec![1.0; 4], vec![1.0; 4], vec![1.0; 4]];
        block(&mut output, 2000.0);
        assert_eq!(output[0], [1.0, 1.5, 2.0, 2.5]);
        assert_eq!(output[1], [1.0, 0.5, 0.0, -0.5]);
        assert_eq!(output[2], [1.0; 4]);
        let mut rest = vec![vec![0.0; 16], vec![0.0; 16]];
        block(&mut rest, 2000.0);
        assert_eq!(&rest[0][..8], [2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.0]);
        assert!(rest[0][8..].iter().all(|s| *s == 0.0), "{:?}", rest[0]);
        assert_eq!(previewing(), None);
        let mut after = vec![vec![0.0; 4], vec![0.0; 4]];
        block(&mut after, 2000.0);
        assert_eq!(after[0], [0.0; 4]);

        // A mono buffer goes to both sides.
        play(
            "m.wav",
            wav::Audio {
                rate: 1000,
                channels: vec![vec![0.25; 4]],
            },
        );
        let mut both = vec![vec![0.0; 2], vec![0.0; 2]];
        block(&mut both, 1000.0);
        assert_eq!(both, [[0.25, 0.25], [0.25, 0.25]]);

        // A stopped preview adds nothing more.
        stop();
        assert_eq!(previewing(), None);
        let mut stopped = vec![vec![0.0; 2], vec![0.0; 2]];
        block(&mut stopped, 1000.0);
        assert_eq!(stopped, [[0.0, 0.0], [0.0, 0.0]]);
    }
}
