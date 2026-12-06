//! Publish the latest timeline state to the mascot server without blocking the app, and
//! keep the singers the Signal Graph shows as portraits.
pub(super) mod server;
pub(super) mod vocals;

use mascot_render_protocol::{now_unix_ms, PlaybackRequest};
use repl_extension_api::tracks::Tracks;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Default)]
struct State {
    playback: Playback,
    /// The singer of each track's input, by track id, while the pane is in the layout.
    input_singers: HashMap<String, String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    f(state.get_or_insert_with(State::default))
}

/// The app's per-frame call: publish `tracks` while `open`, and stop when it closes.
pub(crate) fn update(open: bool, tracks: Option<&Tracks>) {
    with_state(|state| {
        state.playback.update(open, tracks);
        state.input_singers = tracks
            .filter(|_| open)
            .map_or_else(Default::default, |tracks| {
                vocals::input_singers(tracks, &state.playback.voices)
            });
    });
}

/// The app exits: stop the mascot and the server this DLL started.
pub(crate) fn exit() {
    with_state(|state| {
        state.playback.shut_down();
        state.input_singers.clear();
    });
}

/// Whether the pane is in the layout and the app is not closing, as of the last update.
pub(crate) fn shown() -> bool {
    with_state(|state| state.playback.enabled)
}

pub(crate) fn input_singers() -> HashMap<String, String> {
    with_state(|state| state.input_singers.clone())
}

/// Sends to `address` from now on, without starting a server.
pub(super) fn send_to(address: SocketAddr) {
    with_state(|state| state.playback = Playback::at(address));
}

struct Playback {
    address: SocketAddr,
    use_editor_config: bool,
    enabled: bool,
    last_read: Option<Instant>,
    last: Option<PlaybackRequest>,
    worker: Option<Worker>,
    voices: vocals::Cache,
    paths: Vec<PathBuf>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            use_editor_config: true,
            ..Self::at(SocketAddr::from(([127, 0, 0, 1], 42152)))
        }
    }
}

impl Playback {
    fn at(address: SocketAddr) -> Self {
        Self {
            address,
            use_editor_config: false,
            enabled: false,
            last_read: None,
            last: None,
            worker: None,
            voices: vocals::Cache::default(),
            paths: Vec::new(),
        }
    }

    fn update(&mut self, enabled: bool, tracks: Option<&Tracks>) {
        let changed = self.enabled != enabled;
        self.enabled = enabled;
        let tracks = tracks.filter(|_| enabled);
        let read_at = tracks.map(|tracks| tracks.read_at);
        let paths = if changed || read_at.is_none() || self.last_read != read_at {
            let paths = tracks.map_or_else(Vec::new, vocals::paths);
            if paths != self.paths {
                self.paths = paths.clone();
                paths
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let request = self.snapshot(tracks);
        if request.is_some() || changed || !paths.is_empty() {
            let vocals = tracks
                .filter(|tracks| tracks.playing)
                .map_or_else(Vec::new, vocals::at_playhead);
            self.worker
                .get_or_insert_with(|| {
                    Worker::start(self.address, self.use_editor_config, self.voices.clone())
                })
                .publish(Update {
                    enabled,
                    request,
                    vocals,
                    paths,
                });
        }
    }

    fn shut_down(&mut self) {
        self.update(false, None);
        self.worker.take();
    }

    fn snapshot(&mut self, tracks: Option<&Tracks>) -> Option<PlaybackRequest> {
        let request = if let Some(tracks) = tracks {
            // The app reads new transport samples about every 100 ms, or
            // immediately after an edit. Repaints must not refresh an old beat.
            if self.last_read == Some(tracks.read_at) {
                return None;
            }
            self.last_read = Some(tracks.read_at);
            PlaybackRequest {
                sent_unix_ms: now_unix_ms()
                    .saturating_sub(tracks.read_at.elapsed().as_millis() as u64),
                playing: tracks.playing,
                beat: Some(tracks.read_playhead.max(0.0)),
                beats_per_second: tracks.tempo / 60.0,
                singing: false,
            }
        } else {
            self.last_read = None;
            let last = self.last.take().filter(|last| last.playing)?;
            PlaybackRequest {
                sent_unix_ms: now_unix_ms(),
                playing: false,
                beat: None,
                ..last
            }
        };
        if !request.playing
            && self.last.as_ref().is_some_and(|last| {
                !last.playing
                    && last.beat == request.beat
                    && last.beats_per_second == request.beats_per_second
            })
        {
            return None;
        }
        self.last = Some(request.clone());
        Some(request)
    }
}

struct Update {
    enabled: bool,
    request: Option<PlaybackRequest>,
    vocals: Vec<(PathBuf, f64)>,
    paths: Vec<PathBuf>,
}

struct Worker {
    latest: Arc<Mutex<Option<Update>>>,
    wake: Option<mpsc::SyncSender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    fn start(address: SocketAddr, use_editor_config: bool, voices: vocals::Cache) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let pending = Arc::clone(&latest);
        let (wake, receiver) = mpsc::sync_channel(1);
        let thread = std::thread::spawn(move || {
            let autostart = use_editor_config && server::editor_enables_mascot();
            server::run(address, autostart, &pending, receiver, &voices);
        });
        Self {
            latest,
            wake: Some(wake),
            thread: Some(thread),
        }
    }

    fn publish(&self, mut update: Update) {
        let mut latest = self.latest.lock().unwrap();
        if update.enabled && update.paths.is_empty() {
            if let Some(previous) = latest.as_mut() {
                update.paths = std::mem::take(&mut previous.paths);
            }
        }
        *latest = Some(update);
        let _ = self.wake.as_ref().unwrap().try_send(());
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.wake.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn post(address: SocketAddr, request: &PlaybackRequest) -> io::Result<()> {
    let body = serde_json::to_vec(request)?;
    http(address, "POST", "/playback", &body)
}

fn http(address: SocketAddr, method: &str, path: &str, body: &[u8]) -> io::Result<()> {
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    let mut status = String::new();
    BufReader::new(stream.take(128)).read_line(&mut status)?;
    if status.split_whitespace().nth(1) == Some("200") {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "mascot server rejected {method} {path}"
        )))
    }
}
