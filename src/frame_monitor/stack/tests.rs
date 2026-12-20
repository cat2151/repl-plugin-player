use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

#[test]
fn a_stack_is_followed_to_the_start_of_the_thread() {
    let (send, receive) = mpsc::channel();
    let (finish, finished) = mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        send.send(unsafe { GetCurrentThreadId() }).unwrap();
        let _ = finished.recv();
    });
    let mut stacks = Stacks::open(receive.recv().unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    stacks.refresh();
    let frames = stacks.sample();
    let names: Vec<String> = frames.iter().map(|pc| stacks.describe(*pc)).collect();
    drop(finish);
    thread.join().unwrap();
    let own = std::env::current_exe().unwrap();
    let own = own.file_name().unwrap().to_string_lossy().into_owned();
    assert!(names.iter().any(|name| name.starts_with(&own)), "{names:?}");
    let outermost = names.last().unwrap().to_lowercase();
    assert!(outermost.starts_with("ntdll.dll"), "{names:?}");
}

#[test]
fn a_module_loaded_after_the_refresh_is_named_even_when_unloaded_again() {
    let mut stacks = Stacks::open(unsafe { GetCurrentThreadId() }).unwrap();
    stacks.refresh();
    let name = "wmvcore.dll";
    assert!(
        stacks
            .modules
            .iter()
            .all(|m| !m.name.eq_ignore_ascii_case(name))
    );
    let library = unsafe { libloading::Library::new(name) }.unwrap();
    let loaded = Stacks::loaded();
    let module = (loaded.iter()).find(|m| m.name.eq_ignore_ascii_case(name));
    let inside = module.unwrap().base + 0x1000;
    stacks.learn(&[inside]);
    drop(library);
    stacks.learn(&[inside, 1]);
    let described = stacks.describe(inside).to_lowercase();
    assert!(described.starts_with(name), "{described}");
}

/// Reading a module that is gone ends the process, not just this test.
#[test]
fn sampling_survives_modules_unloaded_by_other_threads() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let (send, receive) = mpsc::channel();
    let loaders: Vec<_> = ["msftedit.dll", "mfplat.dll", "wmp.dll", "msxml6.dll"]
        .into_iter()
        .map(|name| {
            let send = send.clone();
            std::thread::spawn(move || {
                send.send(unsafe { GetCurrentThreadId() }).unwrap();
                let mut loads = 0;
                while !STOP.load(Ordering::Relaxed) {
                    loads += unsafe { libloading::Library::new(name) }.is_ok() as usize;
                }
                loads
            })
        })
        .collect();
    let mut stacks = Stacks::open(receive.recv().unwrap()).unwrap();
    let began = Instant::now();
    let mut deepest = 0;
    while began.elapsed() < Duration::from_secs(3) {
        stacks.refresh();
        for _ in 0..20 {
            deepest = deepest.max(stacks.sample().len());
        }
    }
    STOP.store(true, Ordering::Relaxed);
    let loads: usize = loaders.into_iter().map(|l| l.join().unwrap()).sum();
    assert!(loads > 10, "{loads} loads");
    assert!(deepest > 5, "{deepest} frames");
}
