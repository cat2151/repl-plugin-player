pub(super) use mascot_render_protocol::pane_frame::{
    PaneFrame as Frame, LENGTH_SIZE as HEADER, MAPPING_NAME as MAPPING, MAPPING_SIZE as CAPACITY,
    MUTEX_NAME as MUTEX,
};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use windows_sys::Win32::{
    Foundation::{FILETIME, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Memory::{
            MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ,
            MEMORY_MAPPED_VIEW_ADDRESS,
        },
        Threading::{
            GetProcessTimes, OpenMutexW, OpenProcess, ReleaseMutex, WaitForSingleObject,
            MUTEX_MODIFY_STATE, PROCESS_QUERY_LIMITED_INFORMATION, SYNCHRONIZATION_SYNCHRONIZE,
        },
    },
};

fn valid(frame: &Frame) -> bool {
    let valid_rect = |rect: [f32; 4]| {
        let [left, top, right, bottom] = rect;
        rect.into_iter().all(f32::is_finite) && right > left && bottom > top
    };
    Path::new(&frame.png_path).is_absolute()
        && valid_rect(frame.view_rect)
        && valid_rect(frame.image_rect)
        && valid_rect(frame.portrait_uv)
        && frame.portrait_uv.iter().all(|v| (0.0..=1.0).contains(v))
        && frame.bend_offset_x.is_none_or(f32::is_finite)
}

pub(super) enum Sample {
    Keep,
    Clear,
    Frame(Frame),
}

#[derive(Default)]
pub(super) struct Feed {
    connection: Option<Connection>,
    writer: Option<Writer>,
}

impl Feed {
    pub fn sample(&mut self, mapping: &str, mutex: &str) -> Sample {
        // Check the old writer even if the mutex is busy or the payload is unchanged.
        if self.writer.as_ref().is_some_and(|writer| !writer.alive()) {
            self.disconnect();
            return Sample::Clear;
        }
        if self.connection.is_none() {
            self.connection = Connection::open(mapping, mutex);
        }
        let Some(connection) = &mut self.connection else {
            return Sample::Clear;
        };
        match connection.copy() {
            Copy::Busy => Sample::Keep,
            Copy::Clear => Sample::Clear,
            Copy::Lost => {
                self.disconnect();
                Sample::Clear
            }
            Copy::Payload(bytes) => self.decode(&bytes),
        }
    }

    fn decode(&mut self, bytes: &[u8]) -> Sample {
        let Ok(frame) = serde_json::from_slice::<Frame>(bytes) else {
            return Sample::Clear;
        };
        if !valid(&frame) {
            return Sample::Clear;
        }
        if self
            .writer
            .as_ref()
            .is_none_or(|writer| writer.pid != frame.writer_pid)
        {
            self.writer = Writer::open(frame.writer_pid);
        }
        if self.writer.as_ref().is_some_and(|writer| {
            writer.alive() && writer.started_unix_ms <= frame.captured_at_unix_ms
        }) {
            Sample::Frame(frame)
        } else {
            self.disconnect();
            Sample::Clear
        }
    }

    fn disconnect(&mut self) {
        self.writer = None;
        self.connection = None;
    }
}

struct Writer {
    pid: u32,
    process: OwnedHandle,
    started_unix_ms: u64,
}

impl Writer {
    fn open(pid: u32) -> Option<Self> {
        // SAFETY: OpenProcess returns an owned handle or null. Each output is a live FILETIME.
        unsafe {
            let process = owned(OpenProcess(
                SYNCHRONIZATION_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            ))?;
            let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
            if GetProcessTimes(
                process.as_raw_handle(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            ) == 0
            {
                return None;
            }
            let ticks =
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            Some(Self {
                pid,
                process,
                started_unix_ms: (ticks / 10_000).saturating_sub(11_644_473_600_000),
            })
        }
    }

    fn alive(&self) -> bool {
        // SAFETY: The process handle is live and was opened with SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }
}

enum Copy {
    Busy,
    Clear,
    Lost,
    Payload(Vec<u8>),
}

struct Connection {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    _mapping: OwnedHandle,
    mutex: OwnedHandle,
    abandoned: Option<Vec<u8>>,
}

// Access to the view is synchronized by the process-shared mutex. No mutex
// ownership or borrowed view bytes survive a call to copy.
unsafe impl Send for Connection {}

impl Connection {
    fn open(mapping: &str, mutex: &str) -> Option<Self> {
        let wide = |name: &str| name.encode_utf16().chain([0]).collect::<Vec<_>>();
        // SAFETY: Both names are NUL-terminated. MapViewOfFile checks the requested size.
        unsafe {
            let mutex = owned(OpenMutexW(
                SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
                0,
                wide(mutex).as_ptr(),
            ))?;
            let mapping = owned(OpenFileMappingW(FILE_MAP_READ, 0, wide(mapping).as_ptr()))?;
            let view = MapViewOfFile(mapping.as_raw_handle(), FILE_MAP_READ, 0, 0, CAPACITY);
            if view.Value.is_null() {
                return None;
            }
            Some(Self {
                view,
                _mapping: mapping,
                mutex,
                abandoned: None,
            })
        }
    }

    fn copy(&mut self) -> Copy {
        // SAFETY: The view covers CAPACITY bytes. The mutex synchronizes with the writer.
        let (abandoned, payload) = unsafe {
            let mutex = self.mutex.as_raw_handle();
            let abandoned = match WaitForSingleObject(mutex, 0) {
                WAIT_TIMEOUT => return Copy::Busy,
                WAIT_OBJECT_0 => false,
                WAIT_ABANDONED => true,
                _ => return Copy::Lost,
            };
            let base = self.view.Value.cast::<u8>();
            let length = u32::from_le_bytes(base.cast::<[u8; HEADER]>().read()) as usize;
            let payload = if length <= CAPACITY - HEADER {
                std::slice::from_raw_parts(base.add(HEADER), length).to_vec()
            } else {
                Vec::new()
            };
            ReleaseMutex(mutex);
            (abandoned, payload)
        };
        // Windows reports abandonment only once. Keep rejecting those exact bytes
        // until the publisher replaces the record.
        if abandoned {
            self.abandoned = Some(payload);
            return Copy::Clear;
        }
        if self.abandoned.as_ref() == Some(&payload) {
            return Copy::Clear;
        }
        self.abandoned = None;
        if payload.is_empty() {
            Copy::Clear
        } else {
            Copy::Payload(payload)
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: This view came from MapViewOfFile and has no other owner.
        unsafe { UnmapViewOfFile(self.view) };
    }
}

unsafe fn owned(handle: std::os::windows::io::RawHandle) -> Option<OwnedHandle> {
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}
