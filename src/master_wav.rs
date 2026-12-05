//! `repl.test.recordWav`: the final master mix, as the scope's master tap passes it, written
//! to a 32-bit float stereo WAV file. The tap reaches here only while the scope's target is
//! the master (-2), which `repl.test.recordWav` sets.
use crate::scope_capture::{Queue, Sample};
use std::{
    fs::File,
    io::BufWriter,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::JoinHandle,
    time::Duration,
};

/// The device's rate, given when the scope starts.
static RATE: AtomicU32 = AtomicU32::new(0);
static RECORDING: AtomicBool = AtomicBool::new(false);
/// Allocated once and never freed, so the audio thread never meets a freed queue.
static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
static WRITER: Mutex<Option<Writer>> = Mutex::new(None);

struct Writer {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Result<u64, String>>,
}

pub fn set_rate(rate: u32) {
    RATE.store(rate, Ordering::Relaxed);
}

/// Called on the audio thread with the master tap's block.
pub fn record(audio: impl Iterator<Item = [f32; 2]>) {
    if !RECORDING.load(Ordering::Acquire) {
        return;
    }
    let Some(queue) = QUEUE.get() else {
        return;
    };
    for stereo in audio {
        queue.push(Sample {
            stereo,
            note: 0,
            epoch: 0,
            serial: 0,
        });
    }
}

/// Starts writing the master to `path`; a relative path is under the user directory.
pub fn start(path: &str) -> Result<String, String> {
    let mut writer = WRITER.lock().map_err(|e| e.to_string())?;
    if writer.is_some() {
        return Err("A WAV recording is already in progress".into());
    }
    let rate = RATE.load(Ordering::Relaxed);
    if rate == 0 {
        return Err("No master tap: the scope has not started".into());
    }
    let path = crate::resources::user_directory()?.join(path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let file = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut wav = hound::WavWriter::new(BufWriter::new(file), spec).map_err(|e| e.to_string())?;
    let queue = Arc::clone(QUEUE.get_or_init(Queue::new));
    while queue.pop().is_some() {} // Samples left after the last stop.
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("master wav".into())
        .spawn(move || {
            let mut frames = 0;
            loop {
                let last = stopped.load(Ordering::Acquire);
                while let Some(sample) = queue.pop() {
                    for value in sample.stereo {
                        wav.write_sample(value).map_err(|e| e.to_string())?;
                    }
                    frames += 1;
                }
                if last {
                    wav.finalize().map_err(|e| e.to_string())?;
                    return Ok(frames);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        })
        .map_err(|e| e.to_string())?;
    RECORDING.store(true, Ordering::Release);
    let shown = path.display().to_string();
    *writer = Some(Writer { path, stop, thread });
    Ok(shown)
}

/// Ends the recording: `(path, frames written)`.
pub fn stop() -> Result<(String, u64), String> {
    let writer = WRITER.lock().map_err(|e| e.to_string())?.take();
    let writer = writer.ok_or("No WAV recording is in progress")?;
    RECORDING.store(false, Ordering::Release);
    writer.stop.store(true, Ordering::Release);
    let frames = (writer.thread.join()).map_err(|_| "The WAV writer panicked".to_owned())??;
    Ok((writer.path.display().to_string(), frames))
}
