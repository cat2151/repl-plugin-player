use super::*;

/// Sings one note through the engine at [`engine`]; skipped unless `VOICEVOX_ENGINE_TEST` is set.
/// The phrase is cached under the user directory like any other.
#[test]
fn the_named_singer_sings_and_a_missing_name_is_an_error() {
    if std::env::var_os("VOICEVOX_ENGINE_TEST").is_none() {
        return;
    }
    let score = json!({"notes": [
        {"key": null, "frame_length": 15, "lyric": ""},
        {"key": 60, "frame_length": 45, "lyric": "ら"},
        {"key": null, "frame_length": 10, "lyric": ""}
    ]})
    .to_string();
    let sing = |character: Option<&str>, style: Option<&str>| {
        synthesize(
            &score,
            6000,
            Singer {
                character: character.map(str::to_owned),
                style: style.map(str::to_owned),
            },
            24_000,
            15,
            12_000,
        )
    };
    let metan = sing(Some("四国めたん"), Some("ノーマル")).unwrap();
    let zundamon = sing(Some("ずんだもん"), Some("ノーマル")).unwrap();
    assert_ne!(metan, zundamon);
    let metan = singing::Singing::read(&metan).unwrap();
    let zundamon = singing::Singing::read(&zundamon).unwrap();
    assert_eq!(metan.character, "四国めたん");
    assert_eq!(zundamon.character, "ずんだもん");
    assert_eq!(metan.intervals, zundamon.intervals);
    assert!(!metan.intervals.is_empty());
    let unnamed = sing(None, None).unwrap_err();
    assert!(unnamed.contains("四国めたん"), "{unnamed}");
    let missing = sing(Some("存在しないキャラ"), Some("ノーマル")).unwrap_err();
    assert!(missing.contains("四国めたん"), "{missing}");
}
