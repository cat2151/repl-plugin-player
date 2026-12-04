//! Timeline seconds to beats over the master tempo points.
use super::projection::{number, Audio};
use serde_json::Value;
use std::path::PathBuf;

// UAPMD master tempo points are seconds and BPM, not independent clip tempos.
pub(super) struct Clock {
    segments: Vec<(f64, f64, f64)>, // seconds, accumulated quarter notes, BPM
}

impl Clock {
    pub(super) fn new(points: &[Value], default: f64) -> Self {
        let mut bpm = points
            .first()
            .map_or(default, |p| number(&p["bpm"], default))
            .max(1.0);
        let mut segments = vec![(0.0, 0.0, bpm)];
        for point in points {
            let seconds = number(&point["seconds"], 0.0).max(0.0);
            let beat = Self::convert(&segments, seconds);
            bpm = number(&point["bpm"], bpm).max(1.0);
            segments.push((seconds, beat, bpm));
        }
        Self { segments }
    }

    fn convert(segments: &[(f64, f64, f64)], seconds: f64) -> f64 {
        let &(start, beat, bpm) = segments
            .iter()
            .rev()
            .find(|s| s.0 <= seconds)
            .unwrap_or(&segments[0]);
        beat + (seconds - start) * bpm / 60.0
    }

    pub(super) fn beat(&self, seconds: f64) -> f64 {
        Self::convert(&self.segments, seconds)
    }

    /// The timeline seconds at `beat`, the inverse of [`Self::beat`].
    pub(super) fn seconds(&self, beat: f64) -> f64 {
        let &(start, at, bpm) = (self.segments.iter().rev())
            .find(|s| s.1 <= beat)
            .unwrap_or(&self.segments[0]);
        start + (beat - at) * 60.0 / bpm
    }

    pub(super) fn bpm(&self, seconds: f64) -> f64 {
        let segment = self.segments.iter().rev().find(|s| s.0 <= seconds);
        segment.unwrap_or(&self.segments[0]).2
    }

    pub(super) fn audio(&self, path: PathBuf, start: f64, end: f64, offset: f64) -> Audio {
        let mut points = vec![(self.beat(start), offset)];
        points.extend(
            self.segments
                .iter()
                .filter(|(seconds, _, _)| start < *seconds && *seconds < end)
                .map(|(seconds, beat, _)| (*beat, offset + seconds - start)),
        );
        points.push((self.beat(end), offset + end - start));
        Audio {
            path,
            points,
            live_frames: None,
        }
    }
}
