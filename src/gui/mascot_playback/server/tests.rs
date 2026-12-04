use super::*;

#[test]
fn reads_only_the_saved_mascot_flag() {
    for (json, expected) in [
        (
            r#"{"mascot_enabled":true,"voicevox_engine":"X:/voicevox/run.exe"}"#,
            true,
        ),
        (r#"{"mascot_enabled":false}"#, false),
        (r#"{"session":null}"#, false),
    ] {
        let status: EditorStatus = serde_json::from_str(json).unwrap();
        assert_eq!(status.mascot_enabled, expected);
    }
}

#[test]
fn searches_in_the_same_order_as_cat_smf_editor() {
    assert_eq!(
        candidates(
            Path::new("X:/projects/repl-plugin-player/target/release/repl-plugin-player.exe"),
            Some(std::ffi::OsStr::new("X:/tools")),
        ),
        [
            PathBuf::from("X:/projects/repl-plugin-player/target/release/mascot-render-server.exe"),
            PathBuf::from(
                "X:/projects/mascot-render-server/target/release/mascot-render-server.exe"
            ),
            PathBuf::from("X:/tools/mascot-render-server.exe"),
        ]
    );
}

#[test]
fn reuses_an_external_server_and_throttles_failed_launches() {
    let mut server = Server::default();
    server
        .ensure_started(|| true, || panic!("external server is already ready"))
        .unwrap();
    assert!(server.child.is_none());

    assert!(server
        .ensure_started(|| false, || Err(io::ErrorKind::NotFound.into()))
        .is_err());
    server
        .ensure_started(|| false, || panic!("startup should be throttled"))
        .unwrap();
}
