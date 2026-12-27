use super::{Store, render::audible_from, slice, wav};
use midly::{
    Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    num::{u4, u7, u15, u24, u28},
};
use std::path::PathBuf;

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("repl-buffers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

fn event(delta: u32, kind: TrackEventKind<'static>) -> TrackEvent<'static> {
    TrackEvent {
        delta: u28::new(delta),
        kind,
    }
}

fn note(delta: u32, key: u8, vel: u8) -> TrackEvent<'static> {
    event(
        delta,
        TrackEventKind::Midi {
            channel: u4::new(9),
            message: MidiMessage::NoteOn {
                key: u7::new(key),
                vel: u7::new(vel),
            },
        },
    )
}

/// Four Note Ons at beats 0, 1, 2 and 3 (480 ticks a beat): a chord on beat 1, a
/// velocity-0 Note On (a Note Off) between, and the tempo doubling at beat 2.
fn four_notes() -> Vec<u8> {
    let tempo = |delta, micros| {
        event(
            delta,
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(micros))),
        )
    };
    let tempo_track = vec![
        tempo(0, 500_000),
        tempo(960, 250_000),
        event(0, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
    ];
    let notes = vec![
        note(0, 36, 100),
        note(240, 36, 0),
        note(240, 38, 100),
        note(0, 42, 90),
        note(480, 36, 100),
        note(480, 40, 100),
        event(0, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
    ];
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(480))),
        tracks: vec![tempo_track, notes],
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).unwrap();
    bytes
}

/// 2 channels at 1000 Hz for 2 s; each sample is its frame number, negated on the right.
fn ramp() -> wav::Audio {
    let left: Vec<f32> = (0..2000).map(|f| f as f32).collect();
    let right = left.iter().map(|s| -s).collect();
    wav::Audio {
        rate: 1000,
        channels: vec![left, right],
    }
}

#[test]
fn note_ons_follow_the_tempo_map() {
    assert_eq!(
        slice::note_on_samples(&four_notes(), 1000).unwrap(),
        [0, 500, 1000, 1250]
    );
}

#[test]
fn slices_end_at_the_next_note_on() {
    let mut store = Store::new(directory("slice"));
    store.put("drum.mid", four_notes()).unwrap();
    store
        .put("drum.wav", wav::encode(&ramp(), 0, 2000).unwrap())
        .unwrap();
    let names = slice::run(&mut store, "drum.wav", "drum.mid", "slice-").unwrap();
    assert_eq!(
        names,
        [
            "slice-00.wav",
            "slice-01.wav",
            "slice-02.wav",
            "slice-03.wav"
        ]
    );
    let bounds: Vec<(usize, f32, f32)> = names
        .iter()
        .map(|name| {
            let audio = wav::decode(&store.get(name).unwrap()).unwrap();
            assert_eq!(audio.rate, 1000);
            (audio.frames(), audio.channels[0][0], audio.channels[1][0])
        })
        .collect();
    assert_eq!(
        bounds,
        [
            (500, 0.0, -0.0),
            (500, 500.0, -500.0),
            (250, 1000.0, -1000.0),
            (750, 1250.0, -1250.0)
        ]
    );
}

#[test]
fn a_shorter_cut_removes_the_slices_left_over() {
    let dir = directory("stale");
    let mut store = Store::new(dir.clone());
    store.put("slice-07.wav", vec![1]).unwrap();
    std::fs::write(dir.join("slice-05.wav"), [1]).unwrap();
    std::fs::write(dir.join("slice-x.wav"), [1]).unwrap();
    store.put("drum.mid", four_notes()).unwrap();
    store
        .put("drum.wav", wav::encode(&ramp(), 0, 2000).unwrap())
        .unwrap();
    slice::run(&mut store, "drum.wav", "drum.mid", "slice-").unwrap();
    let mut files = store.files().unwrap();
    files.sort();
    assert_eq!(
        files,
        [
            "drum.mid",
            "drum.wav",
            "slice-00.wav",
            "slice-01.wav",
            "slice-02.wav",
            "slice-03.wav",
            "slice-x.wav"
        ]
    );
    assert!(store.get("slice-07.wav").is_err());
}

#[test]
fn put_writes_the_bytes_under_the_name() {
    let dir = directory("put");
    let mut store = Store::new(dir.clone());
    let path = store.put("drum.mid", four_notes()).unwrap();
    assert_eq!(path, dir.join("drum.mid"));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        *store.get("drum.mid").unwrap()
    );
    store.put("drum.mid", vec![7]).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), [7]);
    store.clear().unwrap();
    assert!(!path.exists() && store.get("drum.mid").is_err());
    for bad in ["", "../x", "a/b", r"a\b", ".hidden", "c:x"] {
        assert!(store.put(bad, vec![]).is_err(), "{bad}");
    }
}

#[test]
fn silence_after_the_first_note_is_not_audible() {
    let mut audio = wav::Audio {
        rate: 1000,
        channels: vec![vec![0.0; 100], vec![0.0; 100]],
    };
    assert!(!audible_from(&audio, 10));
    audio.channels[1][29] = 0.1;
    assert!(audible_from(&audio, 10));
    assert!(!audible_from(&audio, 30) && !audible_from(&audio, 100));
}

#[test]
fn a_making_lists_the_buffers_not_put_again_since_it_began() {
    let dir = directory("making");
    let mut store = Store::new(dir.clone());
    assert_eq!(store.unmade(), None);
    store.put("drum.mid", vec![1]).unwrap();
    store.put("drum.wav", vec![2]).unwrap();
    store.set_making(true, None);
    assert_eq!(store.unmade().unwrap(), ["drum.mid", "drum.wav"]);
    // Put again with the same bytes, it is made all the same.
    store.put("drum.mid", vec![1]).unwrap();
    store.put("result.wav", vec![3]).unwrap();
    assert_eq!(store.unmade().unwrap(), ["drum.wav"]);
    store.remove("drum.wav").unwrap();
    assert_eq!(store.unmade().unwrap(), Vec::<String>::new());
    store.set_making(false, None);

    // For one buffer alone the others count as made.
    let only = ["drum.wav".to_owned()];
    store.put("drum.wav", vec![4]).unwrap();
    store.set_making(true, Some(&only));
    assert_eq!(store.unmade().unwrap(), only);
    store.remove("drum.wav").unwrap();
    assert!(store.unmade().unwrap().is_empty());
    store.set_making(false, None);
    assert_eq!(store.unmade(), None);
    store.clear().unwrap();
}
