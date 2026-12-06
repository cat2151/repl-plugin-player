//! The engine's singers and the names a phrase picks one by.
use voicevox_voices::{Unresolved, Voice, DEFAULT_STYLE};

/// The engine's singers.
pub(super) fn fetch(agent: &ureq::Agent, engine: &str) -> Result<Vec<Voice>, String> {
    let body = agent
        .get(format!("{engine}/singers"))
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| format!("VOICEVOX /singers: {error}"))?;
    voicevox_voices::voices(&body)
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
