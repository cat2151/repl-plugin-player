//! The sample clock of the realtime arpeggiator. One note sounds at a time, and a new
//! phrase takes over at its own first onset without a silence before it.
//!
//! Separate from [`crate::clock`], whose users rely on equal steps, on finishing the
//! current step before an update and on tying a repeated pitch.
#[cfg(test)]
mod tests;

use crate::latest::Latest;
pub use repl_extension_api::arpeggio::{Note, Place, TempoPoint};
use std::{cell::UnsafeCell, ffi::CStr, ops::Range};

const TICKS_PER_QUARTER: f64 = 480.0;
/// In ticks. Keeps floating-point error from moving an onset that falls on a block's
/// first sample into the neighbouring block.
const ROUNDING: f64 = 1e-6;

/// The song's tempo from `seconds` on, where the song is at `tick`.
#[derive(Clone, Copy, Debug)]
pub struct Tempo {
    pub seconds: f64,
    pub tick: f64,
    pub bpm: f64,
}

/// The tempo map of `points`, which are in order of time. As in UAPMD's, the first tempo
/// also holds before its point, and of several at one time the last counts.
pub fn tempo_map(points: &[TempoPoint]) -> Vec<Tempo> {
    let mut map: Vec<Tempo> = Vec::with_capacity(points.len() + 1);
    for &TempoPoint { seconds, bpm } in points {
        let Some(last) = map.last_mut() else {
            map.push(Tempo {
                seconds: 0.0,
                tick: 0.0,
                bpm,
            });
            if seconds > 0.0 {
                map.push(Tempo {
                    seconds,
                    tick: seconds * ticks_per_second(bpm),
                    bpm,
                });
            }
            continue;
        };
        if seconds > last.seconds {
            let tick = last.tick + (seconds - last.seconds) * ticks_per_second(last.bpm);
            map.push(Tempo { seconds, tick, bpm });
        } else {
            last.bpm = bpm;
        }
    }
    map
}

/// One cycle of notes in ticks (480 per quarter note), repeated from tick 0.
#[derive(Clone, Debug)]
pub struct Phrase {
    /// In order of `tick`, one per tick.
    pub notes: Vec<Note>,
    pub loop_ticks: u32,
    /// The speed without a song.
    pub bpm: f64,
    /// The song's tempo map. When not empty, the transport's position decides the tick.
    pub song: Vec<Tempo>,
}

/// The host's transport at the start of a block.
#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub playing: bool,
    /// The block's frames before the start of the transport. A phrase without a song begins
    /// after them.
    pub preroll: u32,
    /// Nothing sounds before sample 0.
    pub sample: i64,
    /// The first sample of the loop and the one after its last.
    pub loop_range: Option<(i64, i64)>,
}

impl Phrase {
    pub(crate) fn check(&self) -> Result<(), &'static CStr> {
        // The upper bound limits the onsets of one audio block.
        let valid_bpm = |bpm: f64| bpm > 0.0 && bpm <= 60_000.0;
        let last = self.notes.last().ok_or(c"the phrase has no notes")?;
        if last.tick >= self.loop_ticks {
            return Err(c"a note starts after the end of the phrase");
        }
        if self
            .notes
            .windows(2)
            .any(|pair| pair[0].tick >= pair[1].tick)
        {
            return Err(c"the notes are not in order of their ticks");
        }
        if self
            .notes
            .iter()
            .any(|note| note.length == 0 || note.pitch > 127 || !(1..=127).contains(&note.velocity))
        {
            return Err(c"a note has an invalid length, pitch or velocity");
        }
        if !valid_bpm(self.bpm) || self.song.iter().any(|tempo| !valid_bpm(tempo.bpm)) {
            return Err(c"the tempo is out of range");
        }
        if self
            .song
            .iter()
            .any(|tempo| !tempo.seconds.is_finite() || !tempo.tick.is_finite())
            || self
                .song
                .windows(2)
                .any(|pair| pair[0].seconds >= pair[1].seconds || pair[0].tick >= pair[1].tick)
        {
            return Err(c"the tempo map is not in order");
        }
        Ok(())
    }

    /// The first onset at or after `tick`.
    fn onset_from(&self, tick: i64) -> (i64, Note) {
        let cycle = i64::from(self.loop_ticks);
        let start = tick.div_euclid(cycle) * cycle;
        let index = self
            .notes
            .partition_point(|note| start + i64::from(note.tick) < tick);
        match self.notes.get(index) {
            Some(note) => (start + i64::from(note.tick), *note),
            None => (start + cycle + i64::from(self.notes[0].tick), self.notes[0]),
        }
    }

    fn song_tick(&self, sample: i64, rate: f64) -> f64 {
        let seconds = sample as f64 / rate;
        let after = self.song.partition_point(|tempo| tempo.seconds <= seconds);
        let tempo = self.song[after.saturating_sub(1)];
        tempo.tick + (seconds - tempo.seconds) * ticks_per_second(tempo.bpm)
    }

    fn song_sample(&self, tick: i64, rate: f64) -> f64 {
        let tick = tick as f64;
        let after = self.song.partition_point(|tempo| tempo.tick <= tick);
        let tempo = self.song[after.saturating_sub(1)];
        (tempo.seconds + (tick - tempo.tick) / ticks_per_second(tempo.bpm)) * rate
    }
}

fn ticks_per_second(bpm: f64) -> f64 {
    bpm / 60.0 * TICKS_PER_QUARTER
}

#[derive(Default)]
struct Published {
    /// Changes when the next phrase starts over instead of continuing.
    run: u32,
    phrase: Option<Phrase>,
}

#[derive(Default)]
struct Playback {
    run: u32,
    held: Option<u8>,
    /// Where `held` ends when no onset ends it first. None holds it until the next onset.
    release: Option<i64>,
    /// The position at the end of the last block.
    tick: f64,
    /// Without a song, the position is `origin + elapsed * step`: summing up blocks would
    /// drift. A new `step` takes the position reached as its `origin`.
    origin: f64,
    elapsed: u64,
    step: f64,
    /// Where the transport is next unless it jumps.
    next_sample: Option<i64>,
}

/// The part of a block without a jump in position.
struct Segment {
    /// Frames of the block.
    frames: Range<u32>,
    /// The ticks whose events belong here. Adjoining segments share their boundary, so
    /// that no onset is lost or doubled.
    ticks: Range<i64>,
}

impl Playback {
    fn silence(&mut self, at: u32, emit: &mut impl FnMut(u32, u8, bool, u8)) {
        if let Some(pitch) = self.held.take() {
            emit(at, pitch, false, 0);
        }
        self.release = None;
    }

    /// `frame_of` is the frame of a tick, counted from the start of the block.
    fn play(
        &mut self,
        phrase: &Phrase,
        segment: Segment,
        frame_of: impl Fn(i64) -> f64,
        emit: &mut impl FnMut(u32, u8, bool, u8),
    ) {
        let Segment { frames, ticks } = segment;
        let at = |tick| {
            frame_of(tick)
                .round()
                .clamp(f64::from(frames.start), f64::from(frames.end - 1)) as u32
        };
        let mut from = ticks.start;
        while from < ticks.end {
            let (onset, note) = phrase.onset_from(from);
            if let Some(release) = self.release {
                if release < onset.min(ticks.end) {
                    self.silence(at(release), emit);
                }
            }
            if onset >= ticks.end {
                break;
            }
            self.silence(at(onset), emit);
            emit(at(onset), note.pitch, true, note.velocity);
            self.held = Some(note.pitch);
            self.release = Some(onset + i64::from(note.length));
            from = onset + 1;
        }
    }

    fn play_free(
        &mut self,
        phrase: &Phrase,
        frames: u32,
        rate: f64,
        emit: &mut impl FnMut(u32, u8, bool, u8),
    ) -> f64 {
        let step = ticks_per_second(phrase.bpm) / rate;
        if self.step != step {
            self.origin = self.tick;
            self.elapsed = 0;
            self.step = step;
        }
        let (origin, elapsed) = (self.origin, self.elapsed as f64);
        let start = self.tick;
        self.elapsed += u64::from(frames);
        self.tick = origin + self.elapsed as f64 * step;
        let segment = Segment {
            frames: 0..frames,
            ticks: (start - ROUNDING).ceil() as i64..(self.tick - ROUNDING).ceil() as i64,
        };
        let frame_of = |tick| (tick as f64 - origin) / step - elapsed;
        self.play(phrase, segment, frame_of, emit);
        self.next_sample = None;
        self.tick
    }

    fn play_song(
        &mut self,
        phrase: &Phrase,
        frames: u32,
        rate: f64,
        transport: Transport,
        emit: &mut impl FnMut(u32, u8, bool, u8),
    ) -> Place {
        let range = transport.loop_range.filter(|(start, end)| start < end);
        let mut sample = transport.sample;
        if let Some((start, end)) = range {
            if sample >= end {
                sample = start + (sample - start) % (end - start);
            }
        }
        if self.next_sample != Some(sample) {
            self.release = None;
        }
        // An event belongs to the first sample at or after it. The song's end and a loop's
        // ends are rounded to samples, so an onset just before the loop's end is the one at
        // its start, and an onset just before the start is still heard.
        let first_tick =
            |sample| (phrase.song_tick(sample - 1, rate) + ROUNDING).floor() as i64 + 1;
        let mut offset = (-sample).clamp(0, i64::from(frames)) as u32;
        sample += i64::from(offset);
        while offset < frames {
            let mut count = frames - offset;
            if let Some((_, end)) = range.filter(|(_, end)| sample < *end) {
                count = i64::from(count).min(end - sample) as u32;
            }
            let next = sample + i64::from(count);
            let segment = Segment {
                frames: offset..offset + count,
                ticks: first_tick(sample)..first_tick(next),
            };
            // A clip's events are rounded down, too.
            let frame_of = |tick| {
                (phrase.song_sample(tick, rate) + ROUNDING).floor() - sample as f64
                    + f64::from(offset)
            };
            self.play(phrase, segment, frame_of, emit);
            offset += count;
            sample = next;
            if let Some((start, _)) = range.filter(|(_, end)| sample == *end) {
                sample = start;
                self.release = None;
            }
        }
        self.next_sample = Some(sample);
        // For a phrase without a song to go on from here.
        self.tick = first_tick(sample) as f64;
        self.step = 0.0;
        Place {
            sample,
            tick: phrase.song_tick(sample, rate),
        }
    }
}

#[derive(Default)]
pub struct Arpeggio {
    latest: Latest<Published>,
    run: UnsafeCell<u32>,
    playback: UnsafeCell<Playback>,
}

impl Arpeggio {
    /// Replaces the phrase from the next block on, keeping the position. The note that
    /// sounds is held until the first onset of `phrase`.
    ///
    /// # Safety
    /// One thread at a time calls `set` and `clear`.
    pub unsafe fn set(&self, phrase: Phrase) -> Result<(), &'static CStr> {
        phrase.check()?;
        unsafe {
            self.latest.write(Published {
                run: *self.run.get(),
                phrase: Some(phrase),
            });
        }
        Ok(())
    }

    /// Ends the sounding note in the next block. The next phrase starts from its beginning.
    ///
    /// # Safety
    /// One thread at a time calls `set` and `clear`.
    pub unsafe fn clear(&self) {
        unsafe {
            let run = self.run.get();
            *run = (*run).wrapping_add(1);
            self.latest.write(Published {
                run: *run,
                phrase: None,
            });
        }
    }

    /// Emits the events of one block as (frame, pitch, on, velocity 1..=127), and returns
    /// where the block ends when it played a phrase. While the transport does not play, the
    /// position stays where it is.
    ///
    /// # Safety
    /// The caller serializes the audio callbacks of this clock.
    pub unsafe fn render(
        &self,
        frames: u32,
        rate: f64,
        transport: Transport,
        mut emit: impl FnMut(u32, u8, bool, u8),
    ) -> Option<Place> {
        if frames == 0 || !rate.is_finite() || rate <= 0.0 {
            return None;
        }
        let emit = &mut emit;
        let state = unsafe { &mut *self.playback.get() };
        let (published, fresh) = unsafe { self.latest.read() };
        if fresh {
            if published.run != state.run {
                state.silence(0, emit);
                *state = Playback {
                    run: published.run,
                    ..Playback::default()
                };
            }
            state.release = None;
        }
        let phrase = published.phrase.as_ref()?;
        if !transport.playing {
            state.silence(0, emit);
            return None;
        }
        if !phrase.song.is_empty() {
            return Some(state.play_song(phrase, frames, rate, transport, emit));
        }
        let preroll = transport.preroll.min(frames);
        if preroll > 0 {
            state.silence(0, emit);
        }
        if preroll < frames {
            let emit = &mut |at, pitch, on, velocity| emit(preroll + at, pitch, on, velocity);
            let tick = state.play_free(phrase, frames - preroll, rate, emit);
            return Some(Place {
                sample: transport.sample + i64::from(frames),
                tick,
            });
        }
        None
    }
}
