use super::*;
use crate::script_ui;
use serde_json::{Value, json};

#[test]
fn enabling_an_extension_turns_it_on_at_once_and_saves_it_for_the_next_startup() {
    let directory =
        std::env::temp_dir().join(format!("rpp-script-extension-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let status = directory.join("status.json");
    let config = directory.join("config.toml");
    std::fs::write(
        &status,
        r#"{"easy": false, "extensions": ["builtin/keyboard"]}"#,
    )
    .unwrap();
    let settings = || settings::Settings::new(Ok(status.clone()), Ok(config.clone()));
    let start = || {
        let settings = settings();
        let layout = dock::initial(settings.extensions());
        Editor::new(vec![], settings, None, layout)
    };
    let scope = "builtin/scope";
    let enable = || {
        script_ui::dispatch("ui.enableExtension", &json!({"view":scope})).unwrap();
    };
    // The rest of the same cell can show the pane.
    let show = || script_ui::dispatch("ui.showPane", &json!({"name":scope}));
    let on = [String::from("builtin/keyboard"), scope.into()];
    let mut editor = start();
    script_ui::enable(true);
    assert!(show().is_err());
    for _ in 0..2 {
        enable();
        assert!(show().is_ok());
        editor.apply_extension_enables();
        assert!(script_ui::take_dialog().is_none());
        assert_eq!(editor.settings.extensions(), on);
        assert_eq!(editor.layout.extensions, on);
    }
    let saved = crate::status::read(&status).unwrap();
    assert_eq!(saved["extensions"], json!(on));
    assert_eq!(saved["easy"], false);

    let malformed = "{";
    std::fs::write(&status, malformed).unwrap();
    let mut editor = start();
    enable();
    editor.apply_extension_enables();
    assert!(!editor.error.is_empty());
    assert_eq!(std::fs::read_to_string(&status).unwrap(), malformed);
    assert!(editor.layout.extensions.iter().any(|name| name == scope));
    script_ui::enable(false);
    std::fs::remove_file(&status).unwrap();
    std::fs::remove_dir(&directory).unwrap();
}

#[test]
fn restart_uses_the_dialog_close_path_and_survives_ui_teardown() {
    let missing = Err("Unused test settings".into());
    let settings = settings::Settings::new(missing.clone(), missing);
    let mut editor = Editor::new(vec![], settings, None, dock::initial(&[]));
    script_ui::enable(false);
    assert!(script_ui::dispatch("app.restart", &Value::Null).is_err());
    script_ui::enable(true);
    script_ui::dispatch("app.restart", &Value::Null).unwrap();
    let ctx = egui::Context::default();
    let frame = ctx.run_ui(egui::RawInput::default(), |ui| {
        editor.run_exit_handlers_on_close(ui.ctx());
        editor.dialogs.show(ui.ctx());
    });
    assert!(
        frame.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close)
    );
    frame.drop_without_applying_deltas();
    script_ui::enable(false);
    assert!(script_ui::take_restart_request());
    assert!(!script_ui::take_restart_request());
}
