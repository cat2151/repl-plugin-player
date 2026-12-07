use timeline_view::projection::Clip;

/// The lane of each audio clip of a track and the lanes its overlap group shares, so that
/// audio clips overlapping in time are drawn one above another instead of on top of each
/// other. A clip that overlaps nothing keeps the whole row (lane 0 of 1); MIDI clips are
/// `None` and keep the whole row.
pub(super) fn assign(clips: &[Clip]) -> Vec<Option<(usize, usize)>> {
    let mut order: Vec<usize> = (0..clips.len())
        .filter(|&index| clips[index].audio.is_some())
        .collect();
    order.sort_by(|&a, &b| clips[a].start.total_cmp(&clips[b].start));
    fn close(lanes: &mut [Option<(usize, usize)>], group: &mut Vec<usize>, ends: &mut Vec<f64>) {
        for &index in group.iter() {
            lanes[index] = lanes[index].map(|(lane, _)| (lane, ends.len()));
        }
        group.clear();
        ends.clear();
    }
    let mut lanes = vec![None; clips.len()];
    let mut group: Vec<usize> = Vec::new();
    let mut ends: Vec<f64> = Vec::new();
    for index in order {
        let clip = &clips[index];
        if ends.iter().all(|&end| end <= clip.start) {
            close(&mut lanes, &mut group, &mut ends);
        }
        let lane = match ends.iter().position(|&end| end <= clip.start) {
            Some(lane) => {
                ends[lane] = clip.end;
                lane
            }
            None => {
                ends.push(clip.end);
                ends.len() - 1
            }
        };
        lanes[index] = Some((lane, 0));
        group.push(index);
    }
    close(&mut lanes, &mut group, &mut ends);
    lanes
}

#[cfg(test)]
mod tests {
    use super::*;
    use timeline_view::projection;

    fn clips(spans: &[(f64, f64, bool)]) -> Vec<Clip> {
        spans
            .iter()
            .map(|&(start, end, audio)| {
                let mut clip = projection::project(&serde_json::json!({
                    "sampleRate": 48000,
                    "tracks": [{"clips": [{"clipType": "audio", "filepath": "a.wav",
                        "positionSamples": 0, "durationSamples": 24000}]}]
                }))
                .tracks
                .remove(0)
                .clips
                .remove(0);
                clip.start = start;
                clip.end = end;
                if !audio {
                    clip.audio = None;
                }
                clip
            })
            .collect()
    }

    #[test]
    fn overlapping_audio_clips_share_the_row_and_the_rest_keep_it() {
        let lanes = assign(&clips(&[
            (4.0, 8.0, true),
            (0.0, 2.0, true),
            (4.0, 6.0, true),
            (6.0, 9.0, true),
            (2.0, 4.0, true),
            (5.0, 7.0, false),
            (10.0, 12.0, true),
        ]));
        assert_eq!(
            lanes,
            [
                Some((0, 2)),
                Some((0, 1)),
                Some((1, 2)),
                Some((1, 2)),
                Some((0, 1)),
                None,
                Some((0, 1)),
            ]
        );
    }

    #[test]
    fn clips_at_the_same_place_take_one_lane_each() {
        let lanes = assign(&clips(&[(1.0, 3.0, true); 3]));
        assert_eq!(lanes, [Some((0, 3)), Some((1, 3)), Some((2, 3))]);
    }
}
