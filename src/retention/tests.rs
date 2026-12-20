use super::*;

#[test]
fn expires_only_old_owned_files_outside_the_active_log_session() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let cutoff = now - RETENTION;
    let old = cutoff - Duration::from_secs(1);
    let root = std::env::temp_dir().join(format!("rpp-retention-{}", std::process::id()));
    let logs = root.join(crate::log::DIRECTORY);
    let midi = root.join(MIDI_DIRECTORY);
    let nested = midi.join("100-1-0.mid");
    fs::create_dir_all(&logs).unwrap();
    fs::create_dir_all(&nested).unwrap();
    let active = "2026-12-01_12-00-00_10";
    let expired = "2026-12-01_12-00-00_20";
    let suffixes = [
        "jsonl",
        "frames.jsonl",
        "native.stdout.log",
        "native.stderr.log",
    ];
    let mut remove = vec![
        midi.join("100-1-1.mid"),
        midi.join("100-1-6-outside-song.mid"),
    ];
    let mut keep = vec![
        logs.join("saved.log"),
        midi.join("saved.mid"),
        midi.join("100-1-2.mid.uapmdz"),
        nested.join("100-1-3.mid"),
    ];
    for suffix in suffixes {
        remove.push(logs.join(format!("{expired}.{suffix}")));
        keep.push(logs.join(format!("{active}.{suffix}")));
    }
    for path in remove.iter().chain(&keep) {
        fs::File::create(path).unwrap().set_modified(old).unwrap();
    }
    let boundary = midi.join("100-1-4.mid");
    fs::File::create(&boundary)
        .unwrap()
        .set_modified(cutoff)
        .unwrap();
    let recent = midi.join("100-1-5.mid");
    fs::File::create(&recent)
        .unwrap()
        .set_modified(now)
        .unwrap();
    keep.extend([boundary, recent]);

    expire(&root, Some(OsStr::new(active)), now);

    for path in remove {
        assert!(!path.exists(), "{} should expire", path.display());
    }
    for path in keep {
        assert!(path.is_file(), "{} should be kept", path.display());
        fs::remove_file(path).unwrap();
    }
    for directory in [nested, midi, logs, root] {
        fs::remove_dir(directory).unwrap();
    }
}
