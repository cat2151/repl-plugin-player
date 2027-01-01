//! Set a gain ceiling from the unamplified output since the latest onset.

const ATTACK_SECONDS: f64 = 0.04;
/// A peak that rises by less than this is level: 0.5 dB. With 1 dB, the last seconds of a
/// 5 s attack already count as level.
const GROWTH: f64 = 1.059253725177289;
const LEVEL_LIMIT_SECONDS: f64 = 0.3;
const TAIL_WINDOW_SECONDS: f64 = 0.1;
/// The peak under a tail counts once this many windows are level. While it falls, a slow
/// attack may still be hidden under the tail.
const TAIL_WINDOWS: usize = 6;
const MIN_SIGNAL: f64 = 0.0001; // -80 dBFS
const MAX_BACKGROUND: f64 = 0.001; // -60 dBFS
const SIGNAL_TO_BACKGROUND: f64 = 10.0; // 20 dB
const TARGET_PEAK: f64 = 0.251188643150958; // -12 dBFS
const MAX_GAIN: f64 = 7.943282347242816; // +18 dB

/// What the gain brings to the target peak.
#[derive(Clone, Copy)]
pub(super) enum Reference {
    /// Each onset by itself, only ever raised: a pad.
    Onset,
    /// The loudest since the patch was chosen, raised or lowered: its notes keep their balance.
    Loudest,
}

#[derive(Default)]
struct Onset {
    peak: f64,
    frames: usize,
    /// The peak when it last changed by more than [`GROWTH`], and `frames` at that time.
    level: f64,
    level_since: usize,
    keys: u32,
    /// Output just before this onset, when a larger chord preceded it. 0 once the peak is
    /// this note's own.
    tail: f64,
    window_peak: f64,
    window_frames: usize,
    /// The peaks of the latest windows under the tail, the newest last.
    windows: [f64; TAIL_WINDOWS],
}

impl Onset {
    fn change_level(&mut self) {
        self.level = self.peak;
        self.level_since = self.frames;
    }

    /// The peak stayed level for as long as it took to get there, at most `limit`. A fixed
    /// wait would never raise notes shorter than the wait, such as drums and fast repeats.
    fn is_level(&self, limit: usize) -> bool {
        self.frames - self.level_since >= self.level_since.min(limit)
    }
}

pub(super) struct Measurement {
    attack_frames: usize,
    level_limit: usize,
    tail_window: usize,
    last_peak: f64,
    held: [u128; 16 * 16], // one bit per key, indexed by UMP group and channel
    held_count: u32,
    signal_floor: f64,
    onset: Option<Onset>,
    reference: Reference,
    /// The highest peak of any onset so far.
    loudest: f64,
}

impl Measurement {
    pub(super) fn new(rate: f64, reference: Reference) -> Self {
        Self {
            attack_frames: (rate * ATTACK_SECONDS).ceil() as usize,
            level_limit: (rate * LEVEL_LIMIT_SECONDS).ceil() as usize,
            tail_window: (rate * TAIL_WINDOW_SECONDS).ceil() as usize,
            last_peak: 0.0,
            held: [0; 16 * 16],
            held_count: 0,
            signal_floor: MIN_SIGNAL,
            onset: None,
            reference,
            loudest: 0.0,
        }
    }

    pub(super) fn events(&mut self, mut words: &[u32]) {
        const LENGTHS: [usize; 16] = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4];
        let previous_keys = self.onset.as_ref().map_or(0, |onset| onset.keys);
        while let Some(&word) = words.first() {
            let kind = (word >> 28) as usize;
            let Some((packet, rest)) = words.split_at_checked(LENGTHS[kind]) else {
                self.onset = None;
                return;
            };
            words = rest;
            if kind != 2 && kind != 4 {
                continue;
            }
            let group = (word >> 24) & 15;
            let channel = (word >> 16) & 15;
            let slot = (16 * group + channel) as usize;
            let status = (word >> 20) & 15;
            let key = (word >> 8) & 127;
            let mask = 1u128 << key;
            let already_held = self.held[slot] & mask != 0;
            let velocity = if kind == 4 {
                packet[1] >> 16
            } else {
                word & 127
            };
            match status {
                9 if velocity != 0 => {
                    // All note-ons in this block share the same audio peak.
                    self.held[slot] |= mask;
                    self.held_count += u32::from(!already_held);
                    let keys = self.held_count;
                    let tail = if previous_keys > keys {
                        self.last_peak
                    } else {
                        0.0
                    };
                    self.onset = Some(Onset {
                        keys,
                        tail,
                        windows: [f64::INFINITY; TAIL_WINDOWS],
                        ..Onset::default()
                    });
                }
                8 | 9 => {
                    self.held[slot] &= !mask;
                    self.held_count -= u32::from(already_held);
                }
                11 if key == 120 || key == 123 => {
                    self.held_count -= self.held[slot].count_ones();
                    self.held[slot] = 0;
                    if key == 120 {
                        self.onset = None;
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn observe(&mut self, peak: f64, frames: usize, applied_gain: f64) -> f64 {
        self.last_peak = peak;
        // A low idle signal can be plugin noise. A louder tail must not make
        // the next attack wait for silence.
        if self.held_count == 0 {
            self.signal_floor = if (MIN_SIGNAL..MAX_BACKGROUND).contains(&peak) {
                peak * SIGNAL_TO_BACKGROUND
            } else {
                MIN_SIGNAL
            };
        }
        let lowest = match self.reference {
            Reference::Onset => 1.0,
            Reference::Loudest => 0.0,
        };
        let gain_for = |peak: f64| (TARGET_PEAK / peak).clamp(lowest, MAX_GAIN);
        let Some(onset) = self.onset.as_mut() else {
            return applied_gain.min(gain_for(peak));
        };
        onset.peak = onset.peak.max(peak);
        onset.frames = onset.frames.saturating_add(frames);
        if onset.peak > onset.level * GROWTH {
            onset.change_level();
        }
        // Under a larger chord's tail the peak is not this note's own. Measure it
        // again once; a plain repeated note never qualifies.
        if self.held_count > 0 && onset.tail > onset.peak * 0.5 {
            onset.window_peak = onset.window_peak.max(peak);
            onset.window_frames += frames;
            if onset.window_frames >= self.tail_window {
                if onset.window_peak >= self.signal_floor {
                    onset.windows.rotate_left(1);
                    onset.windows[TAIL_WINDOWS - 1] = onset.window_peak;
                    let highest = onset.windows.iter().copied().fold(0.0, f64::max);
                    let lowest = onset.windows.iter().copied().fold(f64::INFINITY, f64::min);
                    if highest <= lowest * GROWTH {
                        onset.peak = highest;
                        onset.level = onset.level.min(highest);
                        onset.tail = 0.0;
                    }
                }
                onset.window_peak = 0.0;
                onset.window_frames = 0;
            }
        }
        self.loudest = self.loudest.max(onset.peak);
        let ceiling = gain_for(match self.reference {
            Reference::Onset => onset.peak,
            Reference::Loudest => self.loudest,
        });
        // Only a held note that stopped growing can loosen the ceiling. A fading one keeps
        // its peak, and even an unfinished glide stops growing at note-off.
        if self.held_count > 0
            && onset.frames >= self.attack_frames
            && onset.is_level(self.level_limit)
            && peak >= self.signal_floor
        {
            ceiling
        } else {
            applied_gain.min(ceiling)
        }
    }
}
