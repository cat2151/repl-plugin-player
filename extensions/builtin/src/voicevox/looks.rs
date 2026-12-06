//! The mascot server's looks for the singer pane: which singers have one, and showing the
//! chosen singer's look. The PSD file names are fetched off the UI thread; a failed fetch is
//! retried after [`RETRY`].
use super::character;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(3);

static LOOKS: Mutex<Option<MascotLooks>> = Mutex::new(None);

/// Calls `f` with the looks the pane uses.
pub(super) fn with<T>(f: impl FnOnce(&mut MascotLooks) -> T) -> T {
    let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    f(looks.get_or_insert_with(MascotLooks::default))
}

/// Asks the mascot server at `address` from now on.
pub(super) fn ask(address: SocketAddr) {
    *LOOKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(MascotLooks::at(address));
}

pub(super) struct MascotLooks {
    address: SocketAddr,
    psd_file_names: Arc<Mutex<State>>,
    characters: Option<character::Worker>,
}

#[derive(Default)]
enum State {
    #[default]
    Unfetched,
    Fetching,
    Failed(Instant),
    Ready(Arc<[String]>),
}

impl Default for MascotLooks {
    fn default() -> Self {
        Self::at(SocketAddr::from(([127, 0, 0, 1], 42152)))
    }
}

impl MascotLooks {
    pub(super) fn at(address: SocketAddr) -> Self {
        Self {
            address,
            psd_file_names: Arc::default(),
            characters: None,
        }
    }

    /// Shows `to` in place of `from`.
    pub(super) fn change_character(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        self.characters
            .get_or_insert_with(|| character::Worker::start(self.address))
            .change(from, to);
    }

    /// The names last fetched, starting a fetch when none is held.
    pub(super) fn psd_file_names(&self) -> Option<Arc<[String]>> {
        let mut state = (self.psd_file_names.lock()).unwrap_or_else(PoisonError::into_inner);
        let due = match &*state {
            State::Unfetched => true,
            State::Failed(at) => at.elapsed() >= RETRY,
            State::Fetching => false,
            State::Ready(names) => return Some(Arc::clone(names)),
        };
        if due {
            *state = State::Fetching;
            let shared = Arc::clone(&self.psd_file_names);
            let address = self.address;
            std::thread::spawn(move || {
                let fetched = mascot_render_client::mascot_render_server_psd_file_names_at(address);
                *shared.lock().unwrap_or_else(PoisonError::into_inner) = match fetched {
                    Ok(names) => State::Ready(names.into()),
                    Err(_) => State::Failed(Instant::now()),
                };
            });
        }
        None
    }
}

/// Whether the server has a PSD of `singer`; one without is shown as the fallback.
pub(super) fn has_look(psd_file_names: &[String], singer: &str) -> bool {
    psd_file_names.iter().any(|name| name.contains(singer))
}

/// The singers of `voices` the server has a PSD of, each once, in the engine's order.
pub(super) fn with_look<'a>(
    psd_file_names: &[String],
    voices: &'a [voicevox_voices::Voice],
) -> Vec<&'a str> {
    let mut with_look: Vec<&str> = Vec::new();
    for voice in voices {
        let name = voice.name.as_str();
        if !with_look.contains(&name) && has_look(psd_file_names, name) {
            with_look.push(name);
        }
    }
    with_look
}
