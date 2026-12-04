use super::*;
use std::collections::BTreeMap as HashMap;

#[test]
fn places_are_written_when_they_change_and_read_back() {
    let directory = std::env::temp_dir().join(format!("rpp-pane-inputs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let path = directory.join("status.json");
    crate::status::write(&path, "easy", Some(false.into())).unwrap();
    let (mut store, places, error) = Store::open(Some(path.clone()));
    assert!(places.is_empty() && error.is_none());
    let delay = ("builtin/scope".to_owned(), Some("delay-out".to_owned()));
    let track = ("builtin/note-flow".to_owned(), None);
    let saved = HashMap::from([
        (
            delay.clone(),
            Place {
                track: 1,
                port: Some(Port {
                    node: Some(("Delay".into(), 1)),
                    direction: Direction::Input,
                    bus: 0,
                }),
                step: None,
            },
        ),
        (
            track.clone(),
            Place {
                track: 0,
                port: None,
                step: None,
            },
        ),
    ]);
    store
        .save(saved.iter().map(|(key, place)| (key, place.clone())))
        .unwrap();
    assert_eq!(crate::status::read(&path).unwrap()["easy"], false);
    let (_, read, _) = Store::open(Some(path.clone()));
    assert_eq!(read, saved);

    std::fs::write(
        &path,
        r#"{"pane_inputs": [{"view": 3}, {"view": "a/b", "track": 2}]}"#,
    )
    .unwrap();
    let (_, read, _) = Store::open(Some(path));
    let expected = Place {
        track: 2,
        port: None,
        step: None,
    };
    assert_eq!(read, HashMap::from([(("a/b".into(), None), expected)]));
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_step_sequencer_place_reads_its_measure_rows_and_zoom_only_together() {
    let read = |fields: &str| {
        let text =
            format!("pane_inputs = [{{ view = 'builtin/step-sequencer', track = 1{fields} }}]");
        let root: toml::Table = toml::from_str(&text).unwrap();
        read_layout(root["pane_inputs"].clone())
    };
    let inputs = read(", measure = 3, rows = 'penta', zoom = 0.75").unwrap();
    let place = &inputs[&("builtin/step-sequencer".to_owned(), None)];
    assert_eq!(place.step, Kept::new(3, "penta".into(), 0.75));
    assert_eq!(
        read_layout(
            toml::from_str::<toml::Table>(&write_layout(&inputs)).unwrap()["pane_inputs"].clone()
        )
        .unwrap(),
        inputs
    );
    assert_eq!(read("").unwrap().values().next().unwrap().step, None);
    for wrong in [
        ", measure = 3",
        ", measure = 0, rows = 'penta', zoom = 1.0",
        ", measure = 3, rows = 'major', zoom = 1.0",
        ", measure = 3, rows = 'penta', zoom = 1.0, output = true, bus = 0",
    ] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
}
