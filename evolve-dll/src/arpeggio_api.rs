//! Plays the arpeggio clock on one track of the UAPMD host, beside the track's clips.
#[cfg(test)]
mod tests;

use crate::{
    arpeggio::{tempo_map, Arpeggio, Phrase, Tempo, Transport},
    shared_place::SharedPlace,
    ump,
};
use repl_extension_api::arpeggio::{self as abi, Api, Block, Note, Place, TempoPoint};
use std::{
    cell::UnsafeCell,
    ffi::{c_char, c_void, CStr},
    sync::atomic::{AtomicI32, Ordering},
};

/// A Note On that reached an input and has had no Note Off.
#[derive(Clone, Copy)]
struct Sounding {
    track: i32,
    /// The instrument, and with it the group, can change while the note sounds.
    group: u8,
    pitch: u8,
}

#[derive(Default)]
struct Notes {
    sounding: Option<Sounding>,
    /// Left behind on the track the clock played before, until that track's next block.
    left: Option<Sounding>,
}

/// What the control thread last set.
#[derive(Default)]
struct Control {
    points: Vec<TempoPoint>,
    song: Vec<Tempo>,
    phrase: Option<Phrase>,
}

struct Player {
    clock: Arpeggio,
    control: UnsafeCell<Control>,
    track: AtomicI32,
    notes: UnsafeCell<Notes>,
    place: SharedPlace,
}

impl Player {
    fn new() -> Self {
        Self {
            clock: Arpeggio::default(),
            control: UnsafeCell::default(),
            track: AtomicI32::new(-1),
            notes: UnsafeCell::default(),
            place: SharedPlace::default(),
        }
    }

    /// # Safety
    /// One thread at a time calls `set`, `set_song`, `clear` and `tracks_changed`.
    unsafe fn set(&self, track: i32, mut phrase: Phrase) -> Result<(), &'static CStr> {
        if track < 0 {
            return Err(c"no such track");
        }
        let control = unsafe { &mut *self.control.get() };
        phrase.song.clone_from(&control.song);
        phrase.check()?;
        if track != self.track.load(Ordering::Relaxed) {
            // Cleared first: a block in between must not play the old phrase on the new track.
            unsafe { self.clock.clear() };
            self.track.store(track, Ordering::Release);
        }
        control.phrase = Some(phrase.clone());
        unsafe { self.clock.set(phrase) }
    }

    /// The phrase that plays goes on at the song's place, or, when the song is gone, from
    /// the place reached.
    ///
    /// # Safety
    /// See [`Player::set`].
    unsafe fn set_song(&self, points: &[TempoPoint]) {
        let control = unsafe { &mut *self.control.get() };
        if control.points == points {
            return;
        }
        control.points = points.to_vec();
        control.song = tempo_map(points);
        if let Some(phrase) = &mut control.phrase {
            phrase.song.clone_from(&control.song);
            // A map the clock refuses leaves the last one playing; the next `set` tells why.
            let _ = unsafe { self.clock.set(phrase.clone()) };
        }
    }

    /// # Safety
    /// See [`Player::set`].
    unsafe fn clear(&self) {
        unsafe {
            (*self.control.get()).phrase = None;
            self.clock.clear();
        }
    }

    /// # Safety
    /// Audio callbacks are excluded, and see [`Player::set`].
    unsafe fn tracks_changed(&self, index: i32, added: bool) {
        let moved = |track: i32| match (added, track.cmp(&index)) {
            (true, std::cmp::Ordering::Less) => track,
            (true, _) => track + 1,
            (false, std::cmp::Ordering::Less) => track,
            (false, std::cmp::Ordering::Equal) => -1,
            (false, std::cmp::Ordering::Greater) => track - 1,
        };
        let before = self.track.load(Ordering::Relaxed);
        self.track.store(moved(before), Ordering::Release);
        if before >= 0 && moved(before) < 0 {
            unsafe { self.clear() };
        }
        let notes = unsafe { &mut *self.notes.get() };
        for note in [&mut notes.sounding, &mut notes.left] {
            *note = note
                .map(|note| Sounding {
                    track: moved(note.track),
                    ..note
                })
                .filter(|note| note.track >= 0);
        }
    }

    /// # Safety
    /// The audio callbacks are serialized, and `block.words` is writable up to `capacity`.
    unsafe fn render(&self, block: &mut Block) {
        if block.words.is_null() || block.used > block.capacity {
            return;
        }
        let notes = unsafe { &mut *self.notes.get() };
        let words = unsafe { std::slice::from_raw_parts_mut(block.words, block.capacity) };
        let (track, rate, group) = (block.track, block.rate, block.group);
        let used = &mut block.used;
        let target = self.track.load(Ordering::Acquire);
        if target != track && notes.sounding.is_some_and(|note| note.track == track) {
            notes.left = notes.sounding.take();
        }
        if let Some(note) = notes.left.take_if(|note| note.track == track) {
            ump::insert(
                words,
                used,
                0,
                rate,
                ump::note(note.group, note.pitch, false, 0),
            );
        }
        if target != track {
            return;
        }
        let transport = Transport {
            playing: block.playing,
            preroll: block.preroll,
            sample: block.sample,
            loop_range: Some((block.loop_start, block.loop_end)),
        };
        let place = unsafe {
            self.clock
                .render(block.frames, rate, transport, |at, pitch, on, velocity| {
                    if notes.sounding.is_some_and(|note| note.track != track) {
                        notes.left = notes.sounding.take();
                    }
                    if on {
                        let message = ump::note(group, pitch, true, velocity);
                        if ump::insert(words, used, at, rate, message) {
                            notes.sounding = Some(Sounding {
                                track,
                                group,
                                pitch,
                            });
                        }
                    } else if let Some(note) = notes.sounding.take() {
                        let message = ump::note(note.group, note.pitch, false, 0);
                        ump::insert(words, used, at, rate, message);
                    }
                })
        };
        if let Some(place) = place {
            unsafe { self.place.write(place) };
        }
    }
}

unsafe fn get<'a>(h: *mut c_void) -> &'a Player {
    unsafe { &*h.cast::<Player>() }
}

unsafe extern "C" fn create() -> *mut c_void {
    Box::into_raw(Box::new(Player::new())).cast()
}

unsafe extern "C" fn destroy(h: *mut c_void) {
    drop(unsafe { Box::from_raw(h.cast::<Player>()) });
}

unsafe extern "C" fn set(h: *mut c_void, track: i32, phrase: *const abi::Phrase) -> *const c_char {
    let phrase = unsafe { &*phrase };
    let notes = if phrase.count == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(phrase.notes, phrase.count as usize) }.to_vec()
    };
    let phrase = Phrase {
        notes,
        loop_ticks: phrase.loop_ticks,
        bpm: phrase.bpm,
        song: Vec::new(),
    };
    match unsafe { get(h).set(track, phrase) } {
        Ok(()) => std::ptr::null(),
        Err(error) => error.as_ptr(),
    }
}

unsafe extern "C" fn clear(h: *mut c_void) {
    unsafe { get(h).clear() };
}

unsafe extern "C" fn set_song(h: *mut c_void, points: *const TempoPoint, count: u32) {
    let points = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(points, count as usize) }
    };
    unsafe { get(h).set_song(points) };
}

unsafe extern "C" fn track(h: *mut c_void) -> i32 {
    unsafe { get(h) }.track.load(Ordering::Relaxed)
}

unsafe extern "C" fn tracks_changed(h: *mut c_void, index: i32, added: bool) {
    unsafe { get(h).tracks_changed(index, added) };
}

unsafe extern "C" fn render(h: *mut c_void, block: *mut Block) {
    unsafe { get(h).render(&mut *block) };
}

unsafe extern "C" fn place(h: *mut c_void, out: *mut Place) -> bool {
    let Some(place) = unsafe { get(h) }.place.read() else {
        return false;
    };
    unsafe { out.write(place) };
    true
}

#[no_mangle]
pub extern "C" fn repl_arpeggio_api() -> *const Api {
    &Api {
        version: 3,
        note_size: size_of::<Note>(),
        phrase_size: size_of::<abi::Phrase>(),
        tempo_size: size_of::<TempoPoint>(),
        block_size: size_of::<Block>(),
        place_size: size_of::<Place>(),
        create,
        destroy,
        set,
        set_song,
        clear,
        track,
        tracks_changed,
        render,
        place,
    }
}
