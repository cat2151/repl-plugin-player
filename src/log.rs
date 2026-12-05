//! The session log. [`Log::event`] stamps the line and hands it to a writer thread, so
//! the UI/control thread does not wait for the JSON text or the file.
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Instant,
};

pub(crate) const DIRECTORY: &str = "logs";

pub struct Log {
    pub path: PathBuf,
    start: Instant,
    pub execution: u64,
    lines: Option<Sender<Line>>,
    writer: Option<JoinHandle<()>>,
    /// The write error that stopped the writer.
    failure: Arc<Mutex<Option<String>>>,
}

struct Line {
    kind: String,
    details: Value,
    execution: u64,
    monotonic_ms: f64,
}

impl Log {
    pub fn new() -> Result<Self, String> {
        let root = crate::resources::user_directory()
            .map_err(|_| crate::i18n::t("m064"))?
            .join(DIRECTORY);
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let session = format!("{}_{}", local_timestamp(), std::process::id());
        let path = root.join(format!("{session}.jsonl"));
        let file = File::create(&path).map_err(|e| e.to_string())?;
        eprintln!(
            "{}",
            crate::i18n::render("log_path", &[("path", path.display().to_string())])
        );
        let (lines, received) = mpsc::channel();
        let failure = Arc::new(Mutex::new(None));
        let failed = failure.clone();
        let writer = std::thread::Builder::new()
            .name("session log".into())
            .spawn(move || write(file, &session, received, &failed))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            start: Instant::now(),
            execution: 0,
            lines: Some(lines),
            writer: Some(writer),
            failure,
        })
    }
    pub fn event(&mut self, kind: &str, details: Value) -> Result<(), String> {
        let failure = || self.failure.lock().map_or(None, |failure| failure.clone());
        if let Some(error) = failure() {
            return Err(error);
        }
        let line = Line {
            kind: kind.into(),
            details,
            execution: self.execution,
            monotonic_ms: self.start.elapsed().as_secs_f64() * 1000.0,
        };
        match self.lines.as_ref().map(|lines| lines.send(line)) {
            Some(Ok(())) => Ok(()),
            _ => Err(failure().unwrap_or_default()),
        }
    }
}

/// Every line written and flushed once the writer has finished.
impl Drop for Log {
    fn drop(&mut self) {
        self.lines = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// Writes the lines in order, flushing whenever none is waiting.
fn write(file: File, session: &str, lines: Receiver<Line>, failure: &Mutex<Option<String>>) {
    let mut file = BufWriter::new(file);
    while let Ok(first) = lines.recv() {
        let written = std::iter::once(first)
            .chain(lines.try_iter())
            .try_for_each(|line| {
                let line = json!({"session":session,"run":session,"execution":line.execution,"monotonic_ms":line.monotonic_ms,"event":line.kind,"details":line.details});
                writeln!(file, "{line}")
            })
            .and_then(|_| file.flush());
        if let Err(error) = written {
            if let Ok(mut failure) = failure.lock() {
                *failure = Some(error.to_string());
            }
            return;
        }
    }
}

/// Local wall-clock time as `YYYY-MM-DD_HH-MM-SS`, which sorts chronologically.
pub(crate) fn local_timestamp() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // GetLocalTime only writes into the caller-owned SYSTEMTIME and cannot fail.
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}
