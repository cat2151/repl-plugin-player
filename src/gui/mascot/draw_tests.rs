use crate::extension::{
    Extensions,
    tests::{context, frame},
};
use eframe::egui::{self, Mesh, Shape};
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{
        Memory::{
            CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            PAGE_READWRITE, UnmapViewOfFile,
        },
        Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
    },
};

const PUBLISHER: &str = "gui::mascot::draw_tests::publish_from_child";
const FIXTURE: &str = "REPL_MASCOT_TEST_FIXTURE";
const CAPACITY: usize = 64 * 1024;
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96, 248, 207, 240, 31, 0, 4,
    1, 1, 255, 113, 235, 71, 229, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn draws_matched_mascot_frames_and_recovers_the_feed() {
    let directory = std::env::temp_dir().join(format!("repl-mascot-test-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let _directory = FixtureDirectory(&directory);
    std::fs::write(directory.join("open.png"), PNG).unwrap();
    let mapping = format!(r"Local\repl-mascot-test-{}", std::process::id());
    let mutex = format!("{mapping}-mutex");
    let mut publisher = Publisher::start(&directory, &mapping);
    let mut extensions = Extensions::default();
    assert!(
        extensions
            .list("builtin")
            .unwrap()
            .iter()
            .any(|pane| pane.name == "mascot")
    );
    // SAFETY: This workspace DLL exports the matching Rust signature and was
    // checked for the same egui type by the app's loader above.
    let library =
        unsafe { libloading::Library::new(crate::resources::extension("builtin").unwrap()) }
            .unwrap();
    let draw = unsafe {
        library.get::<fn(&mut egui::Ui, &str, &str, Option<egui::Rect>)>(b"repl_mascot_probe")
    }
    .unwrap();
    let ctx = context();
    let mut time = 0.0;
    let mut sample_image = |node| {
        time += 0.016;
        frame(&ctx, time, vec![], |ui| draw(ui, &mapping, &mutex, node))
            .into_iter()
            .find_map(|shape| match shape {
                Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => Some(mesh),
                _ => None,
            })
    };
    let mut sample = || sample_image(None);
    let open = await_mesh(&mut sample, |mesh| mesh.vertices.len() == 4);
    let open_rect = open.calc_bounds();
    let scale = open_rect.width() / 40.0;
    assert!((open_rect.height() - 284.0).abs() < 0.01);
    assert!((open_rect.center().y - 150.0).abs() < 0.01);

    publisher.send("hold-second");
    let started = Instant::now();
    let during = sample().expect("content remains visible during contention");
    assert!(started.elapsed() < Duration::from_millis(250));
    assert_eq!(during.texture_id, open.texture_id);
    assert_eq!(during.calc_bounds(), open_rect);
    publisher.send("unlock");
    // The second texture does not exist yet. Its geometry must stay with its pixels.
    let pending = sample().unwrap();
    assert_eq!(pending.texture_id, open.texture_id);
    assert_eq!(pending.calc_bounds(), open_rect);
    std::fs::write(directory.join("closed-blink.png"), PNG).unwrap();
    let closed = await_mesh(&mut sample, |mesh| mesh.vertices.len() == 65);
    assert_ne!(closed.texture_id, open.texture_id);
    assert!((closed.calc_bounds().top() - open_rect.top() - 10.0 * scale).abs() < 0.01);
    assert!((closed.calc_bounds().bottom() - open_rect.bottom()).abs() < 0.01);
    let first_row_center = closed.vertices[2].pos.x;
    assert!((first_row_center - closed.calc_bounds().center().x - 4.0 * scale).abs() < 0.01);

    publisher.send("first");
    let reused = sample().expect("return to a cached pose");
    assert_eq!(reused.texture_id, open.texture_id);
    assert_eq!(reused.calc_bounds(), open_rect);

    publisher.send("oversized");
    assert!(sample().is_none());
    publisher.send("first");
    await_mesh(&mut sample, |mesh| mesh.vertices.len() == 4);
    publisher.send("abandon");
    assert!(sample().is_none());
    assert!(sample().is_none(), "abandoned bytes must not reappear");
    publisher.send("first");
    await_mesh(&mut sample, |mesh| mesh.vertices.len() == 4);
    publisher.send("clear");
    assert!(sample().is_none());
    publisher.send("first");
    await_mesh(&mut sample, |mesh| mesh.vertices.len() == 4);
    drop(publisher);
    assert!(sample().is_none(), "dead publisher must clear the old pose");
    let _restarted = Publisher::start(&directory, &mapping);
    await_mesh(&mut sample, |mesh| mesh.vertices.len() == 4);

    let node = egui::Rect::from_min_max(egui::pos2(12.0, 12.0), egui::pos2(136.0, 52.0));
    let portrait = sample_image(Some(node)).unwrap();
    assert_eq!(
        egui::Rect::from_points(
            &portrait
                .vertices
                .iter()
                .map(|vertex| vertex.uv)
                .collect::<Vec<_>>()
        ),
        egui::Rect::from_min_max(egui::pos2(0.2, 0.4), egui::pos2(0.8, 0.6)),
    );
    let rect = portrait.calc_bounds();
    assert_eq!(rect.right(), node.right());
    assert!((rect.top() - node.top()).abs() < 0.001);
    assert!((rect.width() / rect.height() - 3.0).abs() < 0.001);
}

fn await_mesh(
    sample: &mut impl FnMut() -> Option<std::sync::Arc<Mesh>>,
    accept: impl Fn(&Mesh) -> bool,
) -> std::sync::Arc<Mesh> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(mesh) = sample().filter(|mesh| accept(mesh)) {
            return mesh;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for mascot mesh"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
}

struct FixtureDirectory<'a>(&'a Path);

impl Drop for FixtureDirectory<'_> {
    fn drop(&mut self) {
        for png in ["open.png", "closed-blink.png"] {
            let _ = std::fs::remove_file(self.0.join(png));
        }
        let _ = std::fs::remove_dir(self.0);
    }
}

struct Publisher {
    child: Child,
    stdout: BufReader<ChildStdout>,
}

impl Publisher {
    fn start(directory: &Path, mapping: &str) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", PUBLISHER, "--nocapture"])
            .env(FIXTURE, directory)
            .env("REPL_MASCOT_TEST_MAPPING", mapping)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut publisher = Self { child, stdout };
        publisher.ack();
        publisher
    }

    fn send(&mut self, command: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{command}").unwrap();
        self.ack();
    }

    fn ack(&mut self) {
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "publisher exited"
            );
            if line.trim() == "MASCOT ACK" {
                return;
            }
        }
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn publish_from_child() {
    let Some(directory) = std::env::var_os(FIXTURE) else {
        return;
    };
    let name = std::env::var("REPL_MASCOT_TEST_MAPPING").unwrap();
    let png = |name| Path::new(&directory).join(name);
    let mut region = Region::open(&name);
    region.lock();
    region.write_frame(&png("open.png"), false);
    region.unlock();
    println!("MASCOT ACK");
    for command in io::stdin().lock().lines() {
        match command.unwrap().as_str() {
            "hold-second" => {
                region.lock();
                region.write_frame(&png("closed-blink.png"), true);
            }
            "unlock" => region.unlock(),
            "oversized" => {
                region.lock();
                region.write(CAPACITY as u32, &[]);
                region.unlock();
            }
            "first" => {
                region.lock();
                region.write_frame(&png("open.png"), false);
                region.unlock();
            }
            "abandon" => {
                let mutex = region.mutex.try_clone().unwrap();
                // SAFETY: The duplicate is live and intentionally abandoned when the thread exits.
                std::thread::spawn(move || unsafe {
                    assert_eq!(
                        WaitForSingleObject(mutex.as_raw_handle(), 1000),
                        WAIT_OBJECT_0
                    );
                })
                .join()
                .unwrap();
            }
            "clear" => {
                region.lock();
                region.write(0, &[]);
                region.unlock();
            }
            command => panic!("unknown publisher command {command}"),
        }
        println!("MASCOT ACK");
    }
}

struct Region {
    _mapping: OwnedHandle,
    mutex: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Region {
    fn open(name: &str) -> Self {
        let wide = |name: &str| name.encode_utf16().chain([0]).collect::<Vec<_>>();
        // SAFETY: Names are NUL-terminated and handles and the view are checked.
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, wide(&format!("{name}-mutex")).as_ptr());
            assert!(!mutex.is_null());
            let mutex = OwnedHandle::from_raw_handle(mutex);
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                CAPACITY as u32,
                wide(name).as_ptr(),
            );
            assert!(!mapping.is_null());
            let mapping = OwnedHandle::from_raw_handle(mapping);
            let view = MapViewOfFile(mapping.as_raw_handle(), FILE_MAP_WRITE, 0, 0, CAPACITY);
            assert!(!view.Value.is_null());
            Self {
                _mapping: mapping,
                mutex,
                view,
            }
        }
    }

    fn lock(&self) {
        // SAFETY: The handle is live and this thread releases it after writing.
        assert_eq!(
            unsafe { WaitForSingleObject(self.mutex.as_raw_handle(), 1000) },
            WAIT_OBJECT_0
        );
    }

    fn unlock(&self) {
        // SAFETY: The calling thread owns the mutex.
        assert_ne!(unsafe { ReleaseMutex(self.mutex.as_raw_handle()) }, 0);
    }

    fn write_frame(&mut self, png: &Path, bent: bool) {
        let captured = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let payload = serde_json::to_vec(&serde_json::json!({
            "writer_pid": std::process::id(),
            "captured_at_unix_ms": captured,
            "png_path": png,
            "psd_path_in_zip": "ずんだもん.psd",
            "view_rect": [20.0, 20.0, 80.0, 80.0],
            "image_rect": if bent { [20.0, 30.0, 80.0, 80.0] } else { [30.0, 20.0, 70.0, 80.0] },
            "portrait_uv": [0.2, 0.4, 0.8, 0.6],
            "bend_offset_x": bent.then_some(4.0),
        }))
        .unwrap();
        self.write(payload.len() as u32, &payload);
    }

    fn write(&mut self, length: u32, bytes: &[u8]) {
        assert!(bytes.len() <= CAPACITY - 4);
        // SAFETY: The caller holds the mutex and the writable mapping covers all bytes.
        unsafe {
            let base = self.view.Value.cast::<u8>();
            base.copy_from_nonoverlapping(length.to_le_bytes().as_ptr(), 4);
            base.add(4)
                .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        }
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        // SAFETY: This view came from MapViewOfFile and has no other owner.
        unsafe { UnmapViewOfFile(self.view) };
    }
}
