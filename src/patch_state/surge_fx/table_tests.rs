use super::*;
use crate::{
    i18n::render,
    patch_state::{
        surge_fx::{PLUGIN_ID, state_in},
        tests::Dir,
    },
};

/// A table's file with `state` (hex) for the preset content `preset`.
fn json(preset: &[u8], state: &str) -> Vec<u8> {
    let hash = key(preset);
    format!(
        r#"{{"format_version":1,"plugin_id":"{PLUGIN_ID}","states":{{"{hash}":{{"path":"p.srgfx","state":"{state}"}}}}}}"#
    )
    .into_bytes()
}

fn saved(dir: &Dir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.file(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn offline() -> Result<Vec<u8>, String> {
    Err("offline".into())
}

#[test]
fn a_table_of_another_shape_is_refused() {
    let good = String::from_utf8(json(b"p", "0aff")).unwrap();
    assert!(Table::parse(good.as_bytes()).is_ok());
    for bad in [
        good.replace(PLUGIN_ID, "other"),
        good.replace(r#""format_version":1"#, r#""format_version":2"#),
        good.replace("0aff", "0af"),
        good.replace("0aff", "zz"),
        "<html>".into(),
    ] {
        assert!(Table::parse(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn the_players_table_is_used_without_fetching() {
    let dir = Dir::new("fx-player");
    let player = saved(&dir, "player.json", &json(b"p", "01"));
    let own = saved(&dir, "own.json", &json(b"p", "02"));
    let table = load_from(&player, &own, || panic!("fetched")).unwrap();
    assert_eq!(table.state(b"p"), Some(&[1u8][..]));
}

#[test]
fn a_missing_or_broken_players_table_is_fetched_into_the_own_cache() {
    let dir = Dir::new("fx-fetch");
    let broken = saved(&dir, "broken.json", b"{");
    for (player, own) in [
        (dir.0.join("none.json"), dir.0.join("cache/a.json")),
        (broken.clone(), saved(&dir, "b.json", &json(b"p", "02"))),
    ] {
        let fetched = json(b"p", "03");
        let table = load_from(&player, &own, || Ok(fetched.clone())).unwrap();
        assert_eq!(table.state(b"p"), Some(&[3u8][..]));
        assert_eq!(std::fs::read(&own).unwrap(), fetched);
    }
    assert_eq!(std::fs::read(broken).unwrap(), b"{");
    assert!(!dir.0.join("none.json").exists());
}

#[test]
fn a_failed_fetch_leaves_the_table_kept_before() {
    let dir = Dir::new("fx-kept");
    let player = dir.0.join("none.json");
    let before = json(b"p", "02");
    let own = saved(&dir, "own.json", &before);
    for fetch in [offline, || Ok(b"<html>".to_vec())] {
        let table = load_from(&player, &own, fetch).unwrap();
        assert_eq!(table.state(b"p"), Some(&[2u8][..]));
        assert_eq!(std::fs::read(&own).unwrap(), before);
    }
    let none = load_from(&player, &dir.0.join("none-either.json"), offline);
    assert_eq!(none, Err("offline".into()));
}

#[test]
fn a_preset_is_its_state_and_one_without_a_state_is_an_error() {
    let dir = Dir::new("fx-state");
    let preset = saved(&dir, "p.srgfx", b"p");
    let other = saved(&dir, "other.srgfx", b"other");
    let table = Table::parse(&json(b"p", "0aff"));
    assert_eq!(state_in(&preset, || &table), Ok(vec![0x0a, 0xff]));
    let names = [("patch", other.display().to_string())];
    let missing = render("patch_state_05", &names);
    assert_eq!(state_in(&other, || &table), Err(missing));
    let names = [("error", "offline".to_string())];
    let failed = render("patch_state_06", &names);
    let offline = Err("offline".into());
    assert_eq!(state_in(&preset, || &offline), Err(failed));
    let unused = || -> &Result<Table, String> { panic!("loaded the table") };
    assert!(state_in(&dir.0.join("none.srgfx"), unused).is_err());
}

#[test]
#[ignore = "Network"]
fn the_published_table_is_accepted() {
    let table = Table::parse(&fetch().unwrap()).unwrap();
    assert!(!table.states.is_empty());
}
