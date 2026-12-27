//! Adds notes to a track's UMP input of one audio block.

/// Units of the JR Timestamps, which are deltas.
const TICKS_PER_SECOND: f64 = 31_250.0;
const JR_TIMESTAMP: u32 = 0x0020_0000;
const JR_TIMESTAMP_MASK: u32 = 0xf0f0_0000;

/// Words of a message by its type, the word's top 4 bits.
const LENGTHS: [usize; 16] = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4];

pub fn note(group: u8, pitch: u8, on: bool, velocity: u8) -> u32 {
    let status = if on { 0x2090_0000 } else { 0x2080_0000 };
    status | u32::from(group & 15) << 24 | u32::from(pitch) << 8 | u32::from(velocity)
}

/// Puts the one-word `message` at `frame` into the first `used` words of `words`, after
/// the events already there up to that time. False when it does not fit.
pub fn insert(words: &mut [u32], used: &mut usize, frame: u32, rate: f64, message: u32) -> bool {
    let target = (f64::from(frame) * TICKS_PER_SECOND / rate).round() as u32;
    let (mut at, mut ticks, mut following) = (0, 0, None);
    while at < *used {
        let word = words[at];
        if word & JR_TIMESTAMP_MASK == JR_TIMESTAMP {
            let next = ticks + (word & 0xffff);
            if next > target {
                following = Some(next - target);
                break;
            }
            ticks = next;
        }
        at += LENGTHS[(word >> 28) as usize];
    }
    let at = at.min(*used);
    let delta = target - ticks;
    let added = 1 + usize::from(delta > 0);
    if *used + added > words.len() {
        return false;
    }
    words.copy_within(at..*used, at + added);
    *used += added;
    if delta > 0 {
        words[at] = JR_TIMESTAMP | delta.min(0xffff);
    }
    words[at + added - 1] = message;
    if let Some(following) = following {
        words[at + added] = JR_TIMESTAMP | following;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::insert;

    const RATE: f64 = 31_250.0;

    /// The messages with the frame each is at.
    fn timed(words: &[u32]) -> Vec<(u32, Vec<u32>)> {
        let (mut at, mut frame, mut found) = (0, 0, Vec::new());
        while at < words.len() {
            let size = super::LENGTHS[(words[at] >> 28) as usize];
            if words[at] >> 20 == 2 {
                frame += words[at] & 0xffff;
            } else {
                found.push((frame, words[at..at + size].to_vec()));
            }
            at += size;
        }
        found
    }

    #[test]
    fn messages_go_between_the_ones_of_a_clip_in_time_order() {
        let clip = [
            0x2090_3c64,
            0x0020_0064,
            0x4080_3c00,
            0x0020_0001,
            0x0020_0063,
            0x2090_4064,
        ];
        for (frame, place) in [(0, 1), (50, 1), (100, 2), (150, 2), (200, 3), (300, 3)] {
            let mut words = [0xffff_ffff; 8];
            words[..6].copy_from_slice(&clip);
            let mut used = 6;
            let mut expected = timed(&clip);
            assert!(insert(&mut words, &mut used, frame, RATE, 0x2090_4864));
            expected.insert(place, (frame, vec![0x2090_4864]));
            assert_eq!(timed(&words[..used]), expected, "at {frame}");
        }
    }

    #[test]
    fn a_full_input_stays_as_it_is() {
        let mut words = [0x2090_3c64, 0x2090_4064, 7];
        let mut used = 2;
        assert!(!insert(&mut words, &mut used, 10, RATE, 1));
        assert_eq!((words, used), ([0x2090_3c64, 0x2090_4064, 7], 2));
        assert!(insert(&mut words, &mut used, 0, RATE, 1));
        assert_eq!((words, used), ([0x2090_3c64, 0x2090_4064, 1], 3));
    }
}
