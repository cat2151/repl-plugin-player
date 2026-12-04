//! The PSD file names the mascot server holds, fetched off the UI thread, and which
//! singers have a look among them. A failed fetch is retried after [`RETRY`].
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct Looks {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
enum State {
    #[default]
    Unfetched,
    Fetching,
    Failed(Instant),
    Ready(Arc<[String]>),
}

impl Looks {
    /// The names last fetched, starting a fetch when none is held.
    pub(super) fn psd_file_names(&self, address: SocketAddr) -> Option<Arc<[String]>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let due = match &*state {
            State::Unfetched => true,
            State::Failed(at) => at.elapsed() >= RETRY,
            State::Fetching => false,
            State::Ready(names) => return Some(Arc::clone(names)),
        };
        if due {
            *state = State::Fetching;
            let shared = Arc::clone(&self.state);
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
pub(in crate::gui) fn has_look(psd_file_names: &[String], singer: &str) -> bool {
    psd_file_names.iter().any(|name| name.contains(singer))
}
