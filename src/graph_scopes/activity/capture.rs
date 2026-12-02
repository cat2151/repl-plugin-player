use super::{Plan, Producer, SerialEvent};
use repl_extension_api::signal_graph::{Edge, Endpoint, EventActivity, Port, TrackActivity};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::{c_char, c_void, CStr},
    sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
    time::Instant,
};

const PULSE_MS: u32 = 180;
const FLOOR_DB: f32 = -60.0;

type Buses = BTreeMap<u32, Level>;

pub(in crate::graph_scopes) struct Capture {
    origin: Instant,
    input: Buses,
    output: Buses,
    nodes: HashMap<String, Buses>,
    events: Vec<(Edge, AtomicU64)>,
    connections: HashMap<i64, usize>,
    serial_inputs: HashMap<i64, usize>,
    serial_outputs: HashMap<i64, usize>,
}

impl Capture {
    pub(super) fn new(plan: &Plan) -> Self {
        let mut capture = Self {
            origin: Instant::now(),
            input: BTreeMap::new(),
            output: BTreeMap::new(),
            nodes: HashMap::new(),
            events: Vec::new(),
            connections: HashMap::new(),
            serial_inputs: HashMap::new(),
            serial_outputs: HashMap::new(),
        };
        for port in &plan.audio {
            let buses = match &port.node {
                Endpoint::Input => &mut capture.input,
                Endpoint::Output => &mut capture.output,
                Endpoint::Node { id } => capture.nodes.entry(id.clone()).or_default(),
            };
            buses.entry(port.bus).or_default();
        }
        for (edge, serial) in &plan.events {
            let index = capture.events.len();
            capture.events.push((edge.clone(), AtomicU64::new(0)));
            if let Some(id) = edge.id {
                capture.connections.insert(id, index);
            }
            match serial {
                Some(SerialEvent::Input(instance)) => {
                    capture.serial_inputs.insert(i64::from(*instance), index);
                }
                Some(SerialEvent::Output(instance)) => {
                    capture.serial_outputs.insert(i64::from(*instance), index);
                }
                None => {}
            }
        }
        capture
    }

    pub(super) fn read(&self, activity: &mut TrackActivity, now: Instant, elapsed: f32) {
        let mut read = |buses: &Buses, node: &Endpoint| {
            for (&bus, level) in buses {
                let strength = level.read(elapsed);
                if strength > 0.0 {
                    activity.audio.insert(
                        Port {
                            node: node.clone(),
                            bus,
                        },
                        strength,
                    );
                }
            }
        };
        read(&self.input, &Endpoint::Input);
        read(&self.output, &Endpoint::Output);
        for (id, buses) in &self.nodes {
            read(buses, &Endpoint::Node { id: id.clone() });
        }
        let now = event_clock(self.origin, now);
        for (edge, time) in &self.events {
            let packed = time.load(Relaxed);
            if let Some(pulse) = event_pulse(packed, now) {
                activity.events.insert(edge.clone(), pulse);
            } else if packed != 0 {
                let _ = time.compare_exchange(packed, 0, Relaxed, Relaxed);
            }
        }
    }
}

fn event_clock(origin: Instant, now: Instant) -> u32 {
    (now.saturating_duration_since(origin).as_millis() as u32).wrapping_add(1)
}

fn event_age(now: u32, then: u32) -> u32 {
    // The producer can publish a newer timestamp after the UI samples its clock.
    (now.wrapping_sub(then) as i32).max(0) as u32
}

fn event_pulse(packed: u64, now: u32) -> Option<EventActivity> {
    let age = event_age(now, (packed >> 32) as u32);
    (packed != 0 && age < PULSE_MS).then(|| EventActivity {
        strength: 1.0 - age as f32 / PULSE_MS as f32,
        progress: (event_age(now, packed as u32) % PULSE_MS) as f32 / PULSE_MS as f32,
    })
}

fn publish_event(time: &AtomicU64, now: u32) {
    // Keep the start of a continuous burst so frequent CCs don't pin the dot
    // to the source. The latest event still controls when it fades.
    let _ = time.try_update(Relaxed, Relaxed, |previous| {
        let last = (previous >> 32) as u32;
        if previous != 0 && now.wrapping_sub(last) as i32 <= 0 {
            return None;
        }
        let started = if previous == 0 || event_age(now, last) >= PULSE_MS {
            now
        } else {
            previous as u32
        };
        Some((u64::from(now) << 32) | u64::from(started))
    });
}

#[derive(Default)]
struct Level {
    pending: AtomicU32,
    display: AtomicU32,
}

impl Level {
    fn read(&self, elapsed: f32) -> f32 {
        let peak = f32::from_bits(self.pending.swap(0, Relaxed));
        let measured = ((20.0 * peak.log10() - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
        let previous = f32::from_bits(self.display.load(Relaxed));
        let strength = measured.max(previous - elapsed * 4.0);
        self.display.store(strength.to_bits(), Relaxed);
        strength
    }
}

pub(in crate::graph_scopes) unsafe extern "C" fn audio(
    capture: *const Producer,
    node: *const c_char,
    source: u32,
    bus: u32,
    buffers: *const *const c_void,
    channels: usize,
    frames: usize,
    doubles: u32,
) -> bool {
    let Producer::Activity(capture) = (unsafe { &*capture }) else {
        return false;
    };
    let buses = match source {
        0 => Some(&capture.input),
        1 if !node.is_null() => unsafe { CStr::from_ptr(node) }
            .to_str()
            .ok()
            .and_then(|id| capture.nodes.get(id)),
        2 => Some(&capture.output),
        _ => None,
    };
    let Some(level) = buses.and_then(|buses| buses.get(&bus)) else {
        return false;
    };
    if channels != 0 {
        let mut peak = 0.0_f32;
        for &buffer in unsafe { std::slice::from_raw_parts(buffers, channels) } {
            if buffer.is_null() {
                continue;
            }
            let channel_peak = if doubles != 0 {
                let samples = unsafe { std::slice::from_raw_parts(buffer.cast::<f64>(), frames) };
                samples
                    .iter()
                    .fold(0.0_f64, |peak, sample| peak.max(sample.abs())) as f32
            } else {
                let samples = unsafe { std::slice::from_raw_parts(buffer.cast::<f32>(), frames) };
                samples
                    .iter()
                    .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
            };
            peak = peak.max(channel_peak);
        }
        if peak > 0.001 {
            level.pending.fetch_max(peak.min(1.0).to_bits(), Relaxed);
        }
    }
    true
}

pub(in crate::graph_scopes) unsafe extern "C" fn events(
    capture: *const Producer,
    source: u32,
    id: i64,
    words: *const u32,
    count: usize,
    frames: usize,
    group: u32,
) {
    let Producer::Activity(capture) = (unsafe { &*capture }) else {
        return;
    };
    let indexes = match source {
        0 => &capture.serial_inputs,
        1 => &capture.connections,
        2 => &capture.serial_outputs,
        _ => return,
    };
    if let Some(&index) = indexes.get(&id) {
        if has_event(
            unsafe { crate::scope_capture::event_words(words, count) },
            frames,
            group,
        ) {
            publish_event(
                &capture.events[index].1,
                event_clock(capture.origin, Instant::now()),
            );
        }
    }
}

fn has_event(mut words: &[u32], frames: usize, group: u32) -> bool {
    let mut at = 0;
    while let Some(&word) = words.first() {
        let kind = (word >> 28) as usize;
        let Some((_, rest)) = words.split_at_checked(crate::scope_capture::UMP_LENGTHS[kind])
        else {
            break;
        };
        words = rest;
        let message_group = (word >> 24) & 15;
        // JR timestamps describe the next payload. Utility packets alone do not light a wire.
        if word & 0xffff_0000 == 0x0020_0000 {
            at = (word & 0xffff) as usize;
        }
        if kind != 0 && at < frames && (group == 0xff || message_group == group) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn ump_activity_requires_a_complete_addressed_message_in_the_block() {
        let stamp = 0x0020_0008;
        let off = 0x2180_4500;
        let cc = 0x22b0_437f;
        assert!(!has_event(&[stamp], 16, 0xff));
        assert!(!has_event(&[stamp, off], 8, 0xff));
        assert!(!has_event(&[stamp, off], 16, 2));
        assert!(!has_event(&[0x4290_4500], 16, 0xff));
        assert!(has_event(&[stamp, off], 16, 1));
        assert!(has_event(&[stamp, off, cc], 16, 2));
    }

    #[test]
    fn continuous_ump_keeps_the_dot_moving() {
        let time = AtomicU64::default();
        publish_event(&time, 1);
        publish_event(&time, 61);
        let pulse = event_pulse(time.load(Relaxed), 91).unwrap();
        assert_eq!(pulse.progress, 0.5);
        assert!(pulse.strength > pulse.progress);
        assert!(event_pulse(time.load(Relaxed), 241).is_none());
        publish_event(&time, 242);
        assert_eq!(event_pulse(time.load(Relaxed), 242).unwrap().progress, 0.0);
    }

    #[test]
    fn multichannel_audio_peak_becomes_db_brightness_then_expires() {
        let mut plan = Plan::default();
        plan.output(1);
        let capture = Producer::Activity(Capture::new(&plan));
        let quiet = [0.0_f32, 0.0001];
        let signal = [-0.1_f32, 0.001];
        let buffers = [
            quiet.as_ptr().cast(),
            quiet.as_ptr().cast(),
            signal.as_ptr().cast(),
        ];
        assert!(!unsafe { audio(&capture, ptr::null(), 2, 0, buffers.as_ptr(), 3, 2, 0) });
        assert!(unsafe { audio(&capture, ptr::null(), 2, 1, buffers.as_ptr(), 3, 2, 0) });
        let Producer::Activity(capture) = capture else {
            unreachable!()
        };
        let mut state = TrackActivity::default();
        capture.read(&mut state, Instant::now(), 0.0);
        assert!((state.audio.values().next().unwrap() - 2.0 / 3.0).abs() < 1e-5);
        state.audio.clear();
        capture.read(&mut state, Instant::now(), 0.25);
        assert!(state.audio.is_empty());
    }
}
