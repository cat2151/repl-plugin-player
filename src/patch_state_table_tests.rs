use super::{
    table::{Plugin, Table, lookup_in, read},
    tests::Dir,
    *,
};
use std::{cell::Cell, collections::BTreeMap};

fn one(root: String) -> Table {
    Table {
        plugins: vec![Plugin {
            format: "CLAP".into(),
            id: "id".into(),
            bundle_path: "D:/plugin.clap".into(),
            roots: vec![root],
        }],
    }
}

/// Looks `patch` up starting from `slot`; the answer and how often the table was made.
fn look_up(
    slot: &mut Option<Table>,
    root: &str,
    patch: &str,
) -> (Result<PatchReference, String>, u32) {
    let made = Cell::new(0);
    let read = || {
        made.set(made.get() + 1);
        Ok(one(root.into()))
    };
    let found = lookup_in(slot, read, |table| reference(table, "CLAP", "id", patch));
    (found, made.get())
}

#[test]
fn the_table_is_made_again_once_only_when_a_patch_is_missing() {
    let dir = Dir::new("remade");
    let (old, new) = (dir.root("old"), dir.root("new"));
    dir.file("old/kept.fxp");
    dir.file("new/added.fxp");
    let mut slot = None;
    let (found, made) = look_up(&mut slot, &old, "kept.fxp");
    assert!(found.is_ok());
    assert_eq!(made, 1);
    let (found, made) = look_up(&mut slot, &new, "kept.fxp");
    assert!(found.is_ok());
    assert_eq!(made, 0);
    let (found, made) = look_up(&mut slot, &new, "added.fxp");
    assert!(found.is_ok());
    assert_eq!(made, 1);
    let (found, made) = look_up(&mut slot, &new, "missing.fxp");
    let names = [("patch", "missing.fxp".into()), ("plugin", "id".into())];
    assert_eq!(found.unwrap_err(), render("patch_state_00", &names));
    assert_eq!(made, 1);
    let (found, made) = look_up(&mut None, &new, "missing.fxp");
    assert!(found.is_err());
    assert_eq!(made, 1);
}

/// A test executable has no player beside it, so asking for one would fail with another message.
#[test]
fn names_are_answered_without_the_player() {
    let unknown = render("patch_state_02", &[("plugin", "no.such.plugin".into())]);
    let patch = patch_reference("CLAP", "no.such.plugin", "p");
    assert_eq!(patch.unwrap_err(), unknown);
    let effect = effect_reference("CLAP", "no.such.plugin", "p", "v");
    assert_eq!(effect.unwrap_err(), unknown);
    let named = effect_preset("CLAP", "no.such.plugin", Path::new("p"));
    assert_eq!(named.unwrap_err(), unknown);
}

/// The table the player printed, without the plugins that have no patches.
fn players_table() -> Table {
    let path = std::env::var_os("RPP_PLAYER_TABLE").expect("RPP_PLAYER_TABLE");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let plugins = json["plugins"].as_array().unwrap().iter();
    Table {
        plugins: plugins
            .map(|p| Plugin {
                format: text(&p["format"]),
                id: text(&p["id"]),
                bundle_path: text(&p["bundle_path"]),
                roots: p["roots"].as_array().unwrap().iter().map(text).collect(),
            })
            .filter(|p| p.format == "CLAP" && !p.roots.is_empty())
            .collect(),
    }
}

/// `RPP_PLAYER_TABLE` names a file holding the JSON the player prints as its
/// table of patch folders.
#[test]
#[ignore = "Set RPP_PLAYER_TABLE to a file with the player's table of patch folders"]
fn the_table_and_the_files_it_names_are_the_players() {
    let (player, ours) = (players_table(), read().unwrap());
    let by_id = |table: &Table| -> BTreeMap<String, Plugin> {
        let plugins = table.plugins.iter().cloned();
        plugins.map(|p| (p.id.clone(), p)).collect()
    };
    assert_eq!(by_id(&player), by_id(&ours));

    let instruments = crate::patch_catalog::instruments(None).unwrap();
    let mut compared = 0;
    for plugin in instruments.as_array().unwrap() {
        let id = plugin["pluginId"].as_str().unwrap();
        let patch = plugin["patches"][0].as_str().unwrap();
        let theirs = reference(&player, "CLAP", id, patch).unwrap();
        assert_eq!(patch_reference("CLAP", id, patch).unwrap(), theirs);
        println!("{id}: {patch}");
        compared += 1;
    }
    assert!(compared > 0);

    let effects = crate::effect_catalog::list().unwrap();
    let mut found = BTreeMap::<&str, u32>::new();
    for effect in effects.as_array().unwrap() {
        let text = |key: &str| effect[key].as_str().unwrap();
        let (id, preset) = (text("pluginId"), text("preset"));
        let named = effect_reference("CLAP", id, preset, text("value")).unwrap();
        let Source::Effect { path, .. } = &named.source else {
            panic!("{id}: {preset}");
        };
        let roots = &player.plugin("CLAP", id).unwrap().roots;
        let theirs = preset.split('/').filter(|_| !preset.is_empty());
        let theirs = theirs.fold(PathBuf::from(&roots[0]), |path, part| path.join(part));
        assert_eq!((path, roots.len()), (&theirs, 1));
        *found.entry(id).or_default() += 1;
    }
    println!("{found:?}");
    for id in ["audio.mikey.Shu", surge_fx::PLUGIN_ID] {
        assert!(found.contains_key(id), "{id}");
    }
}
