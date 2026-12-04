//! The engine's singers and the names a phrase picks one by.
//!
//! The list is fetched off the UI thread; a failed fetch is retried after [`RETRY`].
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use voicevox_voices::{Unresolved, Voice, DEFAULT_STYLE};

const RETRY: Duration = Duration::from_secs(3);

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    catalog: Catalog::Loading,
    fetching: false,
    failed_at: None,
});

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Catalog {
    Loading,
    Ready(Arc<[Voice]>),
    Failed(String),
}

struct Shared {
    catalog: Catalog,
    fetching: bool,
    failed_at: Option<Instant>,
}

/// The latest list, starting a fetch on another thread when none is held or
/// the last one failed [`RETRY`] ago.
pub(crate) fn catalog() -> Catalog {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    let since_failure = shared.failed_at.map(|at| at.elapsed());
    if due(&shared.catalog, shared.fetching, since_failure) {
        shared.fetching = true;
        let spawned = std::thread::Builder::new()
            .name("voicevox-singers".into())
            .spawn(|| {
                let fetched = super::engine()
                    .and_then(|engine| fetch(&super::agent(Duration::from_secs(5)), &engine));
                let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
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

fn due(catalog: &Catalog, fetching: bool, since_failure: Option<Duration>) -> bool {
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
#[cfg(test)]
pub(crate) fn hold(voices: Vec<Voice>) {
    store(
        &mut SHARED.lock().unwrap_or_else(PoisonError::into_inner),
        voices,
    );
}

/// The engine's singers. A successful answer also refreshes the list a pane shows.
pub(super) fn fetch(agent: &ureq::Agent, engine: &str) -> Result<Vec<Voice>, String> {
    let body = agent
        .get(format!("{engine}/singers"))
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| format!("VOICEVOX /singers: {error}"))?;
    let voices = voicevox_voices::voices(&body)?;
    store(
        &mut SHARED.lock().unwrap_or_else(PoisonError::into_inner),
        voices.clone(),
    );
    Ok(voices)
}

/// The voice a phrase names. Both names are required, so that the phrase's text
/// shows which voice sings it; a missing one is an error listing what can be named.
pub(super) fn resolve(
    voices: &[Voice],
    character: Option<&str>,
    style: Option<&str>,
) -> Result<Voice, String> {
    use crate::i18n::render;
    let Some(character) = character else {
        let mut available: Vec<&str> = Vec::new();
        for voice in voices {
            if !available.contains(&voice.name.as_str()) {
                available.push(&voice.name);
            }
        }
        return Err(render(
            "voicevox_character_required",
            &[("available", available.join(", "))],
        ));
    };
    // A named character never falls back to the style id given here.
    let voice =
        voicevox_voices::resolve(voices, DEFAULT_STYLE, Some(character), style).map_err(message)?;
    if style.is_none() {
        let available: Vec<&str> = voices
            .iter()
            .filter(|voice| voice.name == character)
            .map(|voice| voice.style_name.as_str())
            .collect();
        return Err(render(
            "voicevox_style_required",
            &[
                ("character", character.to_owned()),
                ("available", available.join(", ")),
            ],
        ));
    }
    Ok(voice.clone())
}

fn message(unresolved: Unresolved) -> String {
    use crate::i18n::render;
    match unresolved {
        Unresolved::Selected(_) => unreachable!("resolve always names the character"),
        Unresolved::Character {
            character,
            available,
        } => render(
            "voicevox_character_missing",
            &[
                ("character", character),
                ("available", available.join(", ")),
            ],
        ),
        Unresolved::Style {
            character,
            style,
            available,
        } => render(
            "voicevox_style_missing",
            &[
                ("character", character),
                ("style", style),
                ("available", available.join(", ")),
            ],
        ),
    }
}

#[cfg(test)]
mod tests;
