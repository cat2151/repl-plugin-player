use eframe::egui::ColorImage;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

type Pixels = (String, ColorImage);

#[derive(Default)]
struct Jobs {
    pending: Option<String>,
    in_flight: Option<String>,
    result: Option<Pixels>,
    failure: Option<(String, Instant)>,
}

pub(super) struct Loader {
    jobs: Arc<Mutex<Jobs>>,
    wake: mpsc::SyncSender<()>,
}

impl Loader {
    pub fn start() -> Self {
        let jobs = Arc::new(Mutex::new(Jobs::default()));
        let worker = Arc::clone(&jobs);
        let (wake, requests) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while requests.recv().is_ok() {
                let path = {
                    let mut jobs = worker.lock().unwrap();
                    let Some(path) = jobs.pending.take() else {
                        continue;
                    };
                    jobs.in_flight = Some(path.clone());
                    path
                };
                let pixels = load_png(&path);
                let mut jobs = worker.lock().unwrap();
                jobs.in_flight = None;
                if let Some(pixels) = pixels {
                    jobs.result = Some((path, pixels));
                } else {
                    jobs.failure = Some((path, Instant::now()));
                }
            }
        });
        Self { jobs, wake }
    }

    pub fn request(&self, path: String) {
        let mut jobs = self.jobs.lock().unwrap();
        if jobs.pending.as_ref() == Some(&path)
            || jobs.in_flight.as_ref() == Some(&path)
            || jobs
                .result
                .as_ref()
                .is_some_and(|(ready, _)| *ready == path)
            || jobs.failure.as_ref().is_some_and(|(failed, at)| {
                *failed == path && at.elapsed() < Duration::from_secs(1)
            })
        {
            return;
        }
        jobs.pending = Some(path);
        let _ = self.wake.try_send(());
    }

    pub fn take(&self) -> Option<Pixels> {
        self.jobs.lock().unwrap().result.take()
    }
}

fn load_png(path: &str) -> Option<ColorImage> {
    let mut reader = image::ImageReader::open(path).ok()?;
    reader.set_format(image::ImageFormat::Png);
    let rgba = reader.decode().ok()?.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
