//! Hands the clock's last [`Place`] from the audio thread to any reader without waiting:
//! a reader that meets a write in progress reads again.
use repl_extension_api::arpeggio::Place;
use std::sync::atomic::{fence, AtomicI64, AtomicU32, AtomicU64, Ordering};

#[derive(Default)]
pub struct SharedPlace {
    /// Odd while a write is in progress; 0 before the first.
    version: AtomicU32,
    sample: AtomicI64,
    tick: AtomicU64,
}

impl SharedPlace {
    /// # Safety
    /// One thread at a time writes.
    pub unsafe fn write(&self, place: Place) {
        let version = self.version.load(Ordering::Relaxed);
        self.version
            .store(version.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.sample.store(place.sample, Ordering::Relaxed);
        self.tick.store(place.tick.to_bits(), Ordering::Relaxed);
        self.version
            .store(version.wrapping_add(2), Ordering::Release);
    }

    /// The last place written, or None before the first.
    pub fn read(&self) -> Option<Place> {
        loop {
            let before = self.version.load(Ordering::Acquire);
            if before == 0 {
                return None;
            }
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let place = Place {
                sample: self.sample.load(Ordering::Relaxed),
                tick: f64::from_bits(self.tick.load(Ordering::Relaxed)),
            };
            fence(Ordering::Acquire);
            if self.version.load(Ordering::Relaxed) == before {
                return Some(place);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, SharedPlace};

    #[test]
    fn the_reader_sees_whole_places_in_order() {
        const LAST: i64 = 200_000;
        let shared = SharedPlace::default();
        assert_eq!(shared.read(), None);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for sample in 1..=LAST {
                    let place = Place {
                        sample,
                        tick: sample as f64 * 0.5,
                    };
                    unsafe { shared.write(place) };
                }
            });
            let mut seen = 0;
            while seen < LAST {
                if let Some(place) = shared.read() {
                    assert_eq!(place.tick, place.sample as f64 * 0.5);
                    assert!(place.sample >= seen);
                    seen = place.sample;
                }
            }
        });
    }
}
