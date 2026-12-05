use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, Default, PartialEq)]
pub enum IdleStart {
    #[default]
    Waiting,
    IdleSince(Instant),
    Started,
}

impl IdleStart {
    /// Returns true once, after two uninterrupted seconds without activity.
    pub fn should_start(&mut self, active: bool, now: Instant) -> bool {
        if *self == Self::Started {
            return false;
        }
        if active {
            *self = Self::Waiting;
        } else if let Self::IdleSince(since) = *self {
            if now.duration_since(since) >= IDLE {
                *self = Self::Started;
                return true;
            }
        } else {
            *self = Self::IdleSince(now);
        }
        false
    }
}
