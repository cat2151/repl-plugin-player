use super::*;

#[test]
fn the_port_is_the_editors_setting_or_its_default() {
    let directory =
        std::env::temp_dir().join(format!("repl-cat-smf-settings-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("settings.toml");
    assert_eq!(port_in(&path), Ok(voicevox_voices::DEFAULT_PORT));
    for (text, expected) in [
        (
            "window = [0, 0, 1800, 900]\n",
            Some(voicevox_voices::DEFAULT_PORT),
        ),
        (
            "window = [0, 0, 1800, 900]\nvoicevox_port = 50100\n",
            Some(50100),
        ),
        ("voicevox_port = 70000\n", None),
    ] {
        std::fs::write(&path, text).unwrap();
        assert_eq!(port_in(&path).ok(), expected, "{text}");
    }
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
}
