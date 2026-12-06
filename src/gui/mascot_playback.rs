//! Publish the latest timeline state and the chosen singer without blocking the editor.
//! The rest of the app calls in only through thin entries (ADR 0067).
mod character;
#[cfg(all(test, windows))]
mod draw_tests;
mod looks;
pub(crate) mod mascot_regression;
mod server;
mod vocals;

pub(super) use looks::has_look;

use crate::timeline::projection::View;
use mascot_render_protocol::now_unix_ms;
pub(super) use mascot_render_protocol::PlaybackRequest;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(250);

/// Hold the Windows event while this GUI session owns the mascot display.
pub(super) fn register_app() -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::CreateEventW;

    // Match mascot-render-protocol's REPL_RUNNING_EVENT_NAME.
    let name: Vec<_> = r"Local\mascot-render-repl-running-v1"
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: The name is NUL-terminated and the default ACL is used.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    // SAFETY: A non-null handle is owned by this GUI session.
    (!event.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(event) })
}

impl super::Editor {
    /// Publish this frame's timeline to the mascot and hand its singers to the Signal Graph.
    pub(super) fn update_mascot(&mut self, closing: bool, projected: Option<&View>) {
        let mascot_shown = self.layout.has_extension_pane(crate::extension::MASCOT);
        self.mascot_playback
            .update(!closing && mascot_shown, projected, self.timeline_at);
        if let Some(graph) = &mut self.signal_graph {
            graph.input_singers = if mascot_shown {
                self.mascot_playback.input_singers(projected)
            } else {
                Default::default()
            };
        }
    }
}

pub(super) struct Playback {
    address: SocketAddr,
    use_editor_config: bool,
    enabled: bool,
    last_read: Option<Instant>,
    last: Option<PlaybackRequest>,
    worker: Option<Worker>,
    characters: Option<character::Worker>,
    looks: looks::Looks,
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
    pub(super) fn at(address: SocketAddr) -> Self {
        Self {
            address,
            use_editor_config: false,
            enabled: false,
            last_read: None,
            last: None,
            worker: None,
            characters: None,
            looks: looks::Looks::default(),
            voices: vocals::Cache::default(),
            paths: Vec::new(),
        }
    }

    pub(super) fn update(&mut self, enabled: bool, view: Option<&View>, read_at: Instant) {
        let changed = self.enabled != enabled;
        self.enabled = enabled;
        let view = view.filter(|_| enabled);
        let paths = if changed || self.last_read != Some(read_at) {
            let paths = view.map_or_else(Vec::new, vocals::paths);
            if paths != self.paths {
                self.paths = paths.clone();
                paths
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let request = self.snapshot(view, read_at);
        if request.is_some() || changed || !paths.is_empty() {
            let vocals = view
                .filter(|v| v.playing)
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

    pub(super) fn input_singers(
        &self,
        view: Option<&View>,
    ) -> std::collections::HashMap<String, String> {
        view.filter(|_| self.enabled)
            .map_or_else(Default::default, |view| {
                vocals::input_singers(view, &self.voices)
            })
    }

    /// Shows `to` in place of `from`, while the mascot pane is open.
    pub(super) fn change_character(&mut self, from: &str, to: &str) {
        if !self.enabled || from == to {
            return;
        }
        self.characters
            .get_or_insert_with(|| character::Worker::start(self.address))
            .change(from, to);
    }

    /// The mascot server's PSD file names, once fetched.
    pub(super) fn psd_file_names(&self) -> Option<std::sync::Arc<[String]>> {
        self.looks.psd_file_names(self.address)
    }

    pub(super) fn shut_down(&mut self) {
        self.update(false, None, Instant::now());
        self.worker.take();
    }

    fn snapshot(&mut self, view: Option<&View>, read_at: Instant) -> Option<PlaybackRequest> {
        let request = if let Some(view) = view {
            // The editor reads new transport samples about every 100 ms, or
            // immediately after an edit. Repaints must not refresh an old beat.
            if self.last_read == Some(read_at) {
                return None;
            }
            self.last_read = Some(read_at);
            PlaybackRequest {
                sent_unix_ms: now_unix_ms().saturating_sub(read_at.elapsed().as_millis() as u64),
                playing: view.playing,
                beat: Some(view.playhead.max(0.0)),
                beats_per_second: view.tempo / 60.0,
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

pub(super) fn post(address: SocketAddr, request: &PlaybackRequest) -> io::Result<()> {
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
