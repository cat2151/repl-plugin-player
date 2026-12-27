//! Hands the newest value from one writer thread to one reader thread. Neither side
//! waits or fails, and a replaced value is dropped by the writer, so the audio thread
//! can read values that own heap memory.
use std::{
    cell::UnsafeCell,
    sync::atomic::{AtomicU8, Ordering},
};

/// Set in `shared` while the reader has not taken the slot it names.
const FRESH: u8 = 4;

pub struct Latest<T> {
    slots: [UnsafeCell<T>; 3],
    /// Each of the writer, the reader and `shared` always names a different slot.
    writer: UnsafeCell<u8>,
    reader: UnsafeCell<u8>,
    shared: AtomicU8,
}

// The index exchange in `shared` gives every slot one owner at a time.
unsafe impl<T: Send> Sync for Latest<T> {}

impl<T: Default> Default for Latest<T> {
    fn default() -> Self {
        Self {
            slots: Default::default(),
            writer: UnsafeCell::new(0),
            reader: UnsafeCell::new(1),
            shared: AtomicU8::new(2),
        }
    }
}

impl<T> Latest<T> {
    /// # Safety
    /// One thread at a time writes.
    pub unsafe fn write(&self, value: T) {
        unsafe {
            let own = self.writer.get();
            *self.slots[usize::from(*own)].get() = value;
            *own = self.shared.swap(*own | FRESH, Ordering::AcqRel) & !FRESH;
        }
    }

    /// The newest value, and whether it was written since the last call.
    ///
    /// # Safety
    /// One thread at a time reads, and it drops the reference before reading again.
    pub unsafe fn read(&self) -> (&T, bool) {
        let fresh = self.shared.load(Ordering::Relaxed) & FRESH != 0;
        unsafe {
            let own = self.reader.get();
            if fresh {
                *own = self.shared.swap(*own, Ordering::AcqRel) & !FRESH;
            }
            (&*self.slots[usize::from(*own)].get(), fresh)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Latest;

    #[test]
    fn the_reader_sees_whole_values_in_order_and_ends_on_the_last() {
        const LAST: usize = 20_000;
        let latest = Latest::<Vec<usize>>::default();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for value in 1..=LAST {
                    unsafe { latest.write(vec![value; 16]) };
                }
            });
            let mut seen = 0;
            while seen < LAST {
                let (value, fresh) = unsafe { latest.read() };
                if fresh {
                    assert!(value.len() == 16 && value.iter().all(|v| *v == value[0]));
                    assert!(value[0] > seen);
                    seen = value[0];
                }
            }
        });
        assert!(!unsafe { latest.read() }.1);
    }
}
