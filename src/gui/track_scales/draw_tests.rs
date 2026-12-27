use crate::extension::{
    Extensions,
    tests::{context, frame},
};
use eframe::egui::{self, Event, Rect, epaint::Shape};
use repl_extension_api::{
    Frame,
    tracks::{Clip, Note, Track, Tracks},
};

fn labels<'a>(shapes: &'a [Shape], wanted: &'a str) -> impl Iterator<Item = Rect> + 'a {
    shapes.iter().filter_map(move |shape| match shape {
        Shape::Text(text) if text.galley.text().contains(wanted) => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    })
}

/// The beat the playhead is at; the notes of [`track`] end before it.
const PLAYHEAD: f64 = 10.0;

/// `count` notes of each pitch, sounding before [`PLAYHEAD`].
fn notes(pitches: &[(usize, usize)], channel: u8) -> impl Iterator<Item = Note> + '_ {
    pitches.iter().flat_map(move |&(pitch, count)| {
        (0..count).map(move |_| Note {
            pitch: pitch as u8,
            channel,
            start: 0.0,
            end: 1.0,
        })
    })
}

/// A track of `notes` and, on channel 10, `drums`, by (pitch, count).
fn track(label: &str, notes: &[(usize, usize)], drums: &[(usize, usize)]) -> Track {
    Track {
        id: String::new(),
        label: label.into(),
        plugins: String::new(),
        place: Some(0),
        admitted_to_mix: true,
        clips: vec![Clip {
            start: 0.0,
            end: 1.0,
            muted: false,
            name: String::new(),
            notes: self::notes(notes, 0).chain(self::notes(drums, 9)).collect(),
            audio: None,
        }],
    }
}

fn playing(tracks: &[Track]) -> Tracks<'_> {
    Tracks {
        tracks,
        signatures: &[],
        end: PLAYHEAD,
        playhead: PLAYHEAD,
        playing: true,
        repeat: None,
        tempo: 120.0,
        read_at: std::time::Instant::now(),
        read_playhead: PLAYHEAD,
        // Clicks on the pane are not looked at.
        clicks: Box::leak(Box::default()),
    }
}

#[test]
fn track_rows_use_the_project_scale_and_show_notes_and_keys_on_hover() {
    let ctx = context();
    let mut extensions = Extensions::default();
    let tracks = [
        track(
            "Melody",
            &[(60, 2), (62, 1), (65, 4), (67, 1), (71, 1)],
            &[],
        ),
        track("Drums", &[], &[(0, 2), (2, 2), (6, 20)]),
        track("Empty", &[], &[]),
        track("Low Strings", &[(40, 9), (45, 8), (57, 4)], &[]),
        track("Mixed", &[(62, 1), (66, 1), (67, 1)], &[(6, 40)]),
    ];
    let data = Frame {
        step_sequencer: None,
        pattern_song: None,
        pattern_sequencer: None,
        active_notes: &[],
        range: None,
        language: "ja",
        audio: None,
        clips: None,
        tracks: Some(playing(&tracks)),
        signal_graph: None,
        voicevox: None,
        buffers: None,
        audio_comparison: None,
    };
    let mut draw = |ui: &mut egui::Ui| extensions.show("builtin/track-scales", ui, &data);
    let summary = frame(&ctx, 0.0, vec![], &mut draw);
    let project = labels(&summary, "全トラック").next().unwrap();
    let melody = labels(&summary, "Melody").next().unwrap();
    let drums = labels(&summary, "Drums").next().unwrap();
    let empty = labels(&summary, "Empty").next().unwrap();
    let bass = labels(&summary, "Low Strings (Bass)").next().unwrap();
    assert_eq!(labels(&summary, "(Bass)").count(), 1);
    let mixed = labels(&summary, "Mixed").next().unwrap();
    assert!(
        project.top() < melody.top() && melody.top() < drums.top() && drums.top() < empty.top()
    );
    for row in [project, melody, mixed] {
        assert!(labels(&summary, "A minor").any(|scale| row.y_range().contains(scale.center().y)));
    }
    assert!(labels(&summary, "C major").next().is_none());
    assert!(labels(&summary, "-").any(|dash| drums.y_range().contains(dash.center().y)));
    assert!(labels(&summary, "notes:").next().is_none());
    assert!(labels(&summary, "Ch.10").next().is_none());

    frame(
        &ctx,
        1.0,
        vec![Event::PointerMoved(mixed.center())],
        &mut draw,
    );
    let details = frame(&ctx, 2.0, vec![], &mut draw);
    let notes = labels(&details, "notes: D F# G").next().unwrap();
    let promoted = labels(&details, "A minor")
        .find(|scale| scale.left() == notes.left() && scale.top() > notes.bottom())
        .unwrap();
    assert!(labels(&details, "66.7%").any(|fit| promoted.y_range().contains(fit.center().y)));
    assert!(labels(&details, "2/3").any(|fit| promoted.y_range().contains(fit.center().y)));
    assert!(labels(&details, "Bass（最低音から推定）").next().is_none());
    assert!(labels(&details, "トラック単独").next().is_none());

    frame(&ctx, 3.0, vec![Event::PointerGone], &mut draw);
    frame(
        &ctx,
        3.1,
        vec![Event::PointerMoved(drums.center())],
        &mut draw,
    );
    let details = frame(&ctx, 4.0, vec![], &mut draw);
    let used = labels(&details, "notes: C D F#").next().unwrap();
    let channel = labels(&details, "Drum（Ch.10から推定）").next().unwrap();
    assert!(used.top() < channel.top());
    assert!(labels(&details, "100.0%").next().is_none());

    frame(&ctx, 5.0, vec![Event::PointerGone], &mut draw);
    frame(
        &ctx,
        5.1,
        vec![Event::PointerMoved(project.center())],
        &mut draw,
    );
    let details = frame(&ctx, 6.0, vec![], &mut draw);
    let key = labels(&details, "Key=A（Bassより）").next().unwrap();
    let header = labels(&details, "一致率").next().unwrap();
    let alternative = labels(&details, "C major").next().unwrap();
    assert!(key.top() < header.top() && header.top() < alternative.top());
    assert!(labels(&details, "32/33").any(|fit| alternative.y_range().contains(fit.center().y)));

    frame(&ctx, 7.0, vec![Event::PointerGone], &mut draw);
    frame(
        &ctx,
        7.1,
        vec![Event::PointerMoved(bass.center())],
        &mut draw,
    );
    let details = frame(&ctx, 8.0, vec![], &mut draw);
    let notes = labels(&details, "notes: E A").next().unwrap();
    let bass = labels(&details, "Bass（最低音から推定）").next().unwrap();
    let key = labels(&details, "Key=A（notesから推定）").next().unwrap();
    assert!(notes.top() < bass.top() && bass.top() < key.top());
    assert!(labels(&details, "MIDI 40 × 9").next().is_none());
}

#[test]
fn project_row_shows_tied_leaders_only_on_hover() {
    let ctx = context();
    let mut extensions = Extensions::default();
    let tracks = [track("Bass", &[(45, 8)], &[])];
    let data = Frame {
        step_sequencer: None,
        pattern_song: None,
        pattern_sequencer: None,
        active_notes: &[],
        range: None,
        language: "en",
        audio: None,
        clips: None,
        tracks: Some(playing(&tracks)),
        signal_graph: None,
        voicevox: None,
        buffers: None,
        audio_comparison: None,
    };
    let mut draw = |ui: &mut egui::Ui| extensions.show("builtin/track-scales", ui, &data);
    let summary = frame(&ctx, 0.0, vec![], &mut draw);
    let project = labels(&summary, "Project scales").next().unwrap();
    let bass = labels(&summary, "Bass").next().unwrap();
    assert!(labels(&summary, "—").any(|dash| project.y_range().contains(dash.center().y)));
    for scale in ["A major", "A minor"] {
        assert!(labels(&summary, scale).all(|label| label.top() > project.bottom()));
    }

    frame(
        &ctx,
        1.0,
        vec![Event::PointerMoved(project.center())],
        &mut draw,
    );
    let details = frame(&ctx, 2.0, vec![], &mut draw);
    let key = labels(&details, "Key=A (from Bass)").next().unwrap();
    for scale in ["A major", "A minor"] {
        assert!(labels(&details, scale).any(|label| label.top() > key.bottom()));
    }

    frame(&ctx, 3.0, vec![Event::PointerGone], &mut draw);
    frame(
        &ctx,
        3.1,
        vec![Event::PointerMoved(bass.center())],
        &mut draw,
    );
    let details = frame(&ctx, 4.0, vec![], &mut draw);
    assert!(
        labels(&details, "Key=A (inferred from notes)")
            .next()
            .is_some()
    );
}

#[test]
fn all_diatonic_chords_match_their_scale_steps_and_degree_labels() {
    let ctx = context();
    let mut extensions = Extensions::default();
    let scales = [
        (
            2,
            [0, 2, 4, 5, 7, 9, 11],
            ["I", "IIm", "IIIm", "IV", "V", "VIm", "VIIdim"],
            ["IM7", "IIm7", "IIIm7", "IVM7", "V7", "VIm7", "VIIm7(b5)"],
        ),
        (
            9,
            [0, 2, 3, 5, 7, 8, 10],
            ["Im", "IIdim", "bIII", "IVm", "Vm", "bVI", "bVII"],
            ["Im7", "IIm7(b5)", "bIIIM7", "IVm7", "Vm7", "bVIM7", "bVII7"],
        ),
    ];
    for (root, steps, triads, sevenths) in scales {
        let notes = steps.map(|step| (60 + (root + step) % 12, 1));
        let mut tracks = [
            track("Bass", &[(36 + root, 4)], &[]),
            track("Chords", &notes, &[]),
        ];
        for (size, names) in [(3, triads), (4, sevenths)] {
            for (degree, name) in names.into_iter().enumerate() {
                let sounding = (0..size).map(|offset| Note {
                    pitch: 60 + ((root + steps[(degree + 2 * offset) % 7]) % 12) as u8,
                    channel: 0,
                    start: PLAYHEAD,
                    end: PLAYHEAD + 1.0,
                });
                let mut chords = track("Chords", &notes, &[]);
                chords.clips[0].notes.extend(sounding);
                tracks[1] = chords;
                let data = Frame {
                    step_sequencer: None,
                    pattern_song: None,
                    pattern_sequencer: None,
                    active_notes: &[],
                    range: None,
                    language: "en",
                    audio: None,
                    clips: None,
                    tracks: Some(playing(&tracks)),
                    signal_graph: None,
                    voicevox: None,
                    buffers: None,
                    audio_comparison: None,
                };
                let shapes = frame(&ctx, 0.0, vec![], |ui| {
                    extensions.show("builtin/track-scales", ui, &data)
                });
                assert!(
                    shapes.iter().any(|shape| {
                        matches!(shape, Shape::Text(text) if text.galley.text() == name)
                    }),
                    "Missing {name} at tonic pitch class {root}"
                );
            }
        }
    }
}
