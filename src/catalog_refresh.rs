//! A catalog read from the plugin list cache at startup, refreshed by one scan
//! once the GUI has been idle for a while.
use crate::idle_start::IdleStart;
use std::time::Instant;

#[derive(Debug, Default, PartialEq)]
pub enum Refresh {
    /// Nothing to refresh: the startup scan already ran, or the refresh finished.
    #[default]
    Done,
    /// The catalog came from the cache.
    Pending(IdleStart),
    Running,
}

impl Refresh {
    pub fn pending() -> Self {
        Self::Pending(IdleStart::default())
    }
    /// True once, when the refresh should start now.
    pub fn should_start(&mut self, active: bool, now: Instant) -> bool {
        let Self::Pending(idle) = self else {
            return false;
        };
        if !idle.should_start(active, now) {
            return false;
        }
        *self = Self::Running;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn starts_once_after_two_idle_seconds_and_input_restarts_the_wait() {
        let start = Instant::now();
        let mut refresh = Refresh::pending();
        assert!(!refresh.should_start(false, start));
        assert!(!refresh.should_start(false, start + Duration::from_millis(1900)));
        assert!(!refresh.should_start(true, start + Duration::from_millis(1950)));
        assert!(!refresh.should_start(false, start + Duration::from_millis(2000)));
        assert!(!refresh.should_start(false, start + Duration::from_millis(3900)));
        assert!(refresh.should_start(false, start + Duration::from_millis(4000)));
        assert_eq!(refresh, Refresh::Running);
        assert!(!refresh.should_start(false, start + Duration::from_secs(10)));
    }

    #[test]
    fn never_starts_without_a_cached_catalog() {
        let mut refresh = Refresh::Done;
        assert!(!refresh.should_start(false, Instant::now() + Duration::from_secs(60)));
    }
}
