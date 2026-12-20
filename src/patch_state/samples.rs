//! Reads the samples of a sforzando patch before the plugin does.
//!
//! sforzando opens every sample of a patch one after another inside `stateLoad`, which
//! only the control thread may call. On a hard disk each opening takes several ms, over
//! ten seconds for a patch of 2000 samples. Once the files are in the cache of the OS,
//! the same `stateLoad` takes a fraction of that.
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
/// A disk answers several requests sooner than one after another.
const THREADS: usize = 8;
/// What is read of each file. A WAV may keep chunks behind its audio, and without its end
/// the plugin still waits for the disk.
const HEAD: u64 = 256 * 1024;
const TAIL: u64 = 64 * 1024;

/// Windows drops what it caches of a file opened without buffering while nobody else has it
/// open.
pub(super) fn uncache(files: &[PathBuf]) {
    for file in files {
        let _ = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_NO_BUFFERING)
            .open(file);
    }
}

/// Reads both ends of each file, until `cancelled`. A file that cannot be read is left to
/// the plugin.
pub(super) fn read_ahead(files: &[PathBuf], cancelled: &AtomicBool) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(files.len()) {
            scope.spawn(|| {
                let mut read = Vec::with_capacity((HEAD + TAIL) as usize);
                while !cancelled.load(Ordering::Relaxed)
                    && let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    read.clear();
                    let _ = read_ends(file, &mut read);
                }
            });
        }
    });
}

fn read_ends(path: &Path, read: &mut Vec<u8>) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    (&file).take(HEAD).read_to_end(read)?;
    if length > HEAD {
        file.seek(SeekFrom::Start(HEAD.max(length.saturating_sub(TAIL))))?;
        (&file).take(TAIL).read_to_end(read)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_of_a_file_are_read_and_nothing_twice() {
        let path = std::env::temp_dir().join(format!("repl-samples-{}.bin", std::process::id()));
        for length in [0, HEAD - 1, HEAD, HEAD + 10, HEAD + TAIL, HEAD + TAIL + 5] {
            let bytes: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
            std::fs::write(&path, &bytes).unwrap();
            let mut read = Vec::new();
            read_ends(&path, &mut read).unwrap();
            let (head, tail) = bytes.split_at(length.min(HEAD) as usize);
            let tail = &tail[tail.len().saturating_sub(TAIL as usize)..];
            assert!(read == [head, tail].concat(), "{length} bytes");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn missing_files_and_a_cancelled_reading_end() {
        let files = vec![PathBuf::from("no/such/sample.wav"); 20];
        read_ahead(&files, &AtomicBool::new(false));
        read_ahead(&files, &AtomicBool::new(true));
        read_ahead(&[], &AtomicBool::new(false));
    }
}
