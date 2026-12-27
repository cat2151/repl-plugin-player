//! Phrases that follow the song's position.
use super::{assert_onsets, even, per_tick, song, Player, Tempo, BLOCKS, RATE};
use crate::arpeggio::{tempo_map, TempoPoint};

#[test]
fn a_song_loop_neither_loses_nor_doubles_an_onset() {
    // Song ends are rounded to samples, so the loop ends lie off the lines by less than one.
    let pitches = [60, 64, 67, 72, 76];
    let samples = per_tick(133.0);
    for (first, last) in [(0, 33), (7, 24)] {
        let line = |index: i64| index as f64 * 120.0 * samples;
        for range in [
            (line(first).floor() as i64, line(last).ceil() as i64),
            (line(first).ceil() as i64, line(last).floor() as i64),
        ] {
            for blocks in BLOCKS {
                let mut player = Player::new(blocks, song(even(&pitches, 120, 60.0), 133.0));
                player.transport.sample = range.0;
                player.transport.loop_range = Some(range);
                let passes = 4;
                let length = range.1 - range.0;
                player.run_to((passes * length) as u64);
                let expected: Vec<_> = (0..=passes)
                    .flat_map(|pass| {
                        (first..last).map(move |index| {
                            let at = (pass * length) as f64 + line(index) - range.0 as f64;
                            (at, pitches[index as usize % 5])
                        })
                    })
                    .take_while(|(at, _)| *at < player.now as f64 - 1.0)
                    .collect();
                let mut onsets = player.onsets();
                onsets.truncate(expected.len().max(onsets.len().saturating_sub(1)));
                assert_onsets(&onsets, &expected);
                player.assert_one_note_sounds();
            }
        }
    }
}

#[test]
fn a_song_is_joined_and_followed_at_its_position() {
    let pitches = [60, 64, 67];
    let samples = per_tick(133.0);
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, song(even(&pitches, 120, 60.0), 133.0));
        let mut expected = Vec::new();
        // Joining in the middle, then a jump back.
        for start in [100_000_i64, 30_000] {
            player.transport.sample = start;
            let from = player.now;
            player.run_to(from + 60_000);
            let first = (start as f64 / samples / 120.0).ceil() as usize;
            expected.extend(
                (first..)
                    .map(|index| {
                        let at = index as f64 * 120.0 * samples - start as f64;
                        (from as f64 + at, pitches[index % 3])
                    })
                    .take_while(|(at, _)| *at < player.now as f64 - 1.0),
            );
        }
        assert_onsets(&player.onsets(), &expected);
        player.assert_one_note_sounds();
    }
}

fn tempos(points: &[(f64, f64)]) -> Vec<Tempo> {
    let points: Vec<_> = points
        .iter()
        .map(|&(seconds, bpm)| TempoPoint { seconds, bpm })
        .collect();
    tempo_map(&points)
}

#[test]
fn a_tempo_map_starts_at_zero_and_keeps_the_last_of_equal_times() {
    let map = |points: &[(f64, f64)]| -> Vec<_> {
        let map = tempos(points);
        map.iter().map(|t| (t.seconds, t.tick, t.bpm)).collect()
    };
    assert_eq!(map(&[]), []);
    assert_eq!(
        map(&[(1.0, 60.0), (1.0, 120.0), (2.0, 30.0)]),
        [(0.0, 0.0, 60.0), (1.0, 480.0, 120.0), (2.0, 1440.0, 30.0)]
    );
    assert_eq!(map(&[(0.0, 60.0), (0.0, 90.0)]), [(0.0, 0.0, 90.0)]);
}

#[test]
fn nothing_sounds_before_the_song_begins() {
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, song(even(&[60, 62], 240, 125.0), 125.0));
        player.transport.preroll = u32::MAX;
        player.transport.sample = -8192;
        player.run_to(8192 + 12_000);
        assert_eq!(player.onsets(), [(8192, 60), (8192 + 11_520, 62)]);
    }
}

#[test]
fn without_a_song_the_notes_begin_after_the_preroll() {
    let mut player = Player::new(&[480], even(&[60, 62], 240, 125.0));
    player.transport.preroll = 480;
    player.run_to(4800);
    player.transport.preroll = 100;
    player.block();
    player.transport.preroll = 0;
    player.run_to(4900 + 12_000);
    assert_eq!(player.onsets(), [(4900, 60), (4900 + 11_520, 62)]);
}

#[test]
fn a_song_with_tempo_changes_keeps_its_lines() {
    let mut following = even(&[60, 64, 67], 120, 60.0);
    // 960 ticks in the first second, then 480, then 1440 per second.
    following.song = tempos(&[(0.0, 120.0), (1.0, 60.0), (3.0, 180.0)])
        .iter()
        .zip([0.0, 960.0, 1920.0])
        .map(|(tempo, tick)| {
            assert_eq!(tempo.tick, tick);
            *tempo
        })
        .collect();
    let seconds = |tick: f64| match tick {
        t if t < 960.0 => t / 960.0,
        t if t < 1920.0 => 1.0 + (t - 960.0) / 480.0,
        t => 3.0 + (t - 1920.0) / 1440.0,
    };
    for blocks in BLOCKS {
        let mut player = Player::new(blocks, following.clone());
        player.run_to(5 * RATE as u64);
        let expected: Vec<_> = (0..)
            .map(|index| {
                (
                    seconds(index as f64 * 120.0) * RATE,
                    [60, 64, 67][index % 3],
                )
            })
            .take_while(|(at, _)| *at < player.now as f64 - 0.5)
            .collect();
        assert_onsets(&player.onsets(), &expected);
    }
}
