//! Read cat-smf-editor's mascot preference and own the child we start.
use super::{http, post, vocals, Update};
use serde::Deserialize;
use std::io;
use std::net::SocketAddr;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

#[derive(Deserialize)]
struct EditorStatus {
    #[serde(default)]
    mascot_enabled: bool,
}

pub(super) fn editor_enables_mascot() -> bool {
    let Some(path) = crate::cat_smf_editor::file("status.json") else {
        return false;
    };
    match read_enabled(&path) {
        Ok(enabled) => enabled,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            false
        }
    }
}

fn read_enabled(path: &Path) -> io::Result<bool> {
    parse_enabled(&std::fs::read(path)?)
}

/// The mascot flag of cat-smf-editor's `status.json`.
pub(in crate::mascot) fn parse_enabled(status: &[u8]) -> io::Result<bool> {
    Ok(serde_json::from_slice::<EditorStatus>(status)?.mascot_enabled)
}

pub(super) fn run(
    address: SocketAddr,
    autostart: bool,
    pending: &Mutex<Option<Update>>,
    receiver: mpsc::Receiver<()>,
    voices: &vocals::Cache,
) {
    let mut server = Server::default();
    let mut retry = None;
    let mut last_error = None;
    loop {
        let update = if let Some(update) = retry.take() {
            match receiver.recv_timeout(Duration::from_millis(250)) {
                Ok(()) => pending.lock().unwrap().take().or(Some(update)),
                Err(mpsc::RecvTimeoutError::Timeout) => Some(update),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            if receiver.recv().is_err() {
                break;
            }
            pending.lock().unwrap().take()
        };
        let Some(mut update) = update else { continue };
        for path in std::mem::take(&mut update.paths) {
            vocals::load(voices, path);
        }
        let result = match &mut update.request {
            Some(request) => {
                request.singing = update.vocals.iter().any(|(path, seconds)| {
                    voices
                        .lock()
                        .unwrap()
                        .get(path)
                        .and_then(Option::as_ref)
                        .is_some_and(|voice| voice.at(*seconds))
                });
                post(address, request)
            }
            None if autostart && update.enabled => health(address),
            None => continue,
        };
        if result.is_ok() {
            last_error = None;
        } else if autostart && update.enabled {
            if let Err(error) = server.ensure_started(|| health(address).is_ok(), spawn) {
                let message = error.to_string();
                if last_error.as_ref() != Some(&message) {
                    eprintln!("mascot-render-server: {message}");
                    last_error = Some(message);
                }
            }
            retry = Some(update);
        }
    }
}

fn health(address: SocketAddr) -> io::Result<()> {
    http(address, "GET", "/health", &[])
}

#[derive(Default)]
pub(in crate::mascot) struct Server {
    child: Option<Child>,
    last_start: Option<Instant>,
}

impl Server {
    pub(in crate::mascot) fn ensure_started(
        &mut self,
        healthy: impl FnOnce() -> bool,
        launch: impl FnOnce() -> io::Result<Child>,
    ) -> io::Result<()> {
        if let Some(child) = &mut self.child {
            if child.try_wait()?.is_none() {
                return Ok(());
            }
            self.child = None;
        }
        if self
            .last_start
            .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
            || healthy()
        {
            return Ok(());
        }
        self.last_start = Some(Instant::now());
        self.child = Some(launch()?);
        Ok(())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            if let Err(error) = child.kill() {
                if !matches!(child.try_wait(), Ok(Some(_))) {
                    eprintln!("mascot-render-server shutdown: {error}");
                    return;
                }
            }
            let _ = child.wait();
        }
    }
}

pub(in crate::mascot) fn candidates(
    editor: &Path,
    search_path: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let name = "mascot-render-server.exe";
    let mut paths = Vec::new();
    if let Some(directory) = editor.parent() {
        paths.push(directory.join(name));
        if matches!(
            directory.file_name().and_then(|s| s.to_str()),
            Some("debug" | "release")
        ) && directory.parent().is_some_and(|p| p.ends_with("target"))
        {
            if let Some(projects) = directory.ancestors().nth(3) {
                paths.push(
                    projects
                        .join("mascot-render-server/target/release")
                        .join(name),
                );
            }
        }
    }
    if let Some(search_path) = search_path {
        paths.extend(std::env::split_paths(search_path).map(|directory| directory.join(name)));
    }
    paths
}

fn spawn() -> io::Result<Child> {
    let editor = std::env::current_exe()?;
    let paths = candidates(&editor, std::env::var_os("PATH").as_deref());
    let path = paths.iter().find(|path| path.is_file()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "executable not found next to the editor, in the sibling release build, or on PATH",
        )
    })?;
    Command::new(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}
