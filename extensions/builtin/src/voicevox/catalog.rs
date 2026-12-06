//! The engine's singers the pane lists, fetched off the UI thread; a failed fetch is retried
//! after [`RETRY`]. Once fetched, the list is kept until the app restarts.
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use voicevox_voices::Voice;

pub(super) const RETRY: Duration = Duration::from_secs(3);

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    catalog: Catalog::Loading,
    fetching: false,
    failed_at: None,
});

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Catalog {
    Loading,
    Ready(Arc<[Voice]>),
    Failed(String),
}

struct Shared {
    catalog: Catalog,
    fetching: bool,
    failed_at: Option<Instant>,
}

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The latest list, starting a fetch on another thread when none is held or
/// the last one failed [`RETRY`] ago.
pub(super) fn catalog() -> Catalog {
    let mut shared = shared();
    let since_failure = shared.failed_at.map(|at| at.elapsed());
    if due(&shared.catalog, shared.fetching, since_failure) {
        shared.fetching = true;
        let spawned = std::thread::Builder::new()
            .name("voicevox-singers".into())
            .spawn(|| {
                let fetched = engine().and_then(|engine| fetch(&engine));
                let mut shared = self::shared();
                shared.fetching = false;
                match fetched {
                    Ok(voices) => store(&mut shared, voices),
                    Err(error) => {
                        shared.failed_at = Some(Instant::now());
                        if !matches!(shared.catalog, Catalog::Ready(_)) {
                            shared.catalog = Catalog::Failed(error);
                        }
                    }
                }
            });
        if let Err(error) = spawned {
            shared.fetching = false;
            shared.failed_at = Some(Instant::now());
            shared.catalog = Catalog::Failed(error.to_string());
        }
    }
    shared.catalog.clone()
}

/// The list held now, without starting a fetch.
pub(super) fn held() -> Catalog {
    shared().catalog.clone()
}

pub(super) fn due(catalog: &Catalog, fetching: bool, since_failure: Option<Duration>) -> bool {
    !fetching
        && match catalog {
            Catalog::Loading => true,
            Catalog::Ready(_) => false,
            Catalog::Failed(_) => since_failure.is_none_or(|elapsed| elapsed >= RETRY),
        }
}

fn store(shared: &mut Shared, voices: Vec<Voice>) {
    shared.failed_at = None;
    shared.catalog = Catalog::Ready(voices.into());
}

/// Holds `voices` as if an engine had answered with them.
pub(super) fn hold(voices: Vec<Voice>) {
    store(&mut shared(), voices);
}

/// The engine's URL, at the port cat-smf-editor's settings name.
fn engine() -> Result<String, String> {
    Ok(format!(
        "http://127.0.0.1:{}",
        crate::cat_smf_editor::voicevox_port()?
    ))
}

/// The singers of the engine at `engine`.
pub(super) fn fetch(engine: &str) -> Result<Vec<Voice>, String> {
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent();
    let body = agent
        .get(format!("{engine}/singers"))
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| format!("VOICEVOX /singers: {error}"))?;
    voicevox_voices::voices(&body)
}
