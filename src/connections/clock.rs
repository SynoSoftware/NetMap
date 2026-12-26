//! The performance counter, which orders trace events and dates the samples
//! that cross the pipe.

use std::time::Duration;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Windows documents that both calls succeed on every version that NetMap runs on.
const COUNTS: &str = "Windows has a performance counter";

/// Measures from its epoch, a raw value of the counter. The frequency is the
/// counter's ticks in one second. Every process of this PC reads the same
/// counter.
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub(super) epoch: i64,
    pub(super) frequency: i64,
}

impl Clock {
    /// Starts now.
    pub(crate) fn new() -> Self {
        let mut frequency = 0;
        // SAFETY: Native output points to a live exclusively borrowed i64.
        unsafe { QueryPerformanceFrequency(&mut frequency) }.expect(COUNTS);
        Self {
            epoch: ticks(),
            frequency,
        }
    }

    pub(crate) fn now(self) -> Duration {
        self.at(ticks()).expect("The counter never runs back")
    }

    /// None for ticks before the epoch.
    pub(super) fn at(self, ticks: i64) -> Option<Duration> {
        let ticks = u64::try_from(i128::from(ticks) - i128::from(self.epoch)).ok()?;
        let frequency = self.frequency as u64;
        Some(Duration::new(
            ticks / frequency,
            ((u128::from(ticks % frequency) * 1_000_000_000) / u128::from(frequency)) as u32,
        ))
    }
}

fn ticks() -> i64 {
    let mut ticks = 0;
    // SAFETY: Native output points to a live exclusively borrowed i64.
    unsafe { QueryPerformanceCounter(&mut ticks) }.expect(COUNTS);
    ticks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qpc_conversion_uses_integer_elapsed_ticks_and_rejects_pre_epoch_events() {
        let clock = Clock {
            epoch: 100,
            frequency: 10_000_000,
        };
        assert_eq!(clock.at(100), Some(Duration::ZERO));
        assert_eq!(clock.at(101), Some(Duration::from_nanos(100)));
        assert_eq!(clock.at(10_000_101), Some(Duration::new(1, 100)));
        assert_eq!(clock.at(99), None);
        let extreme = Clock {
            epoch: i64::MIN,
            frequency: 1,
        };
        assert_eq!(extreme.at(i64::MAX), Some(Duration::from_secs(u64::MAX)));
        let clock = Clock::new();
        let first = clock.now();
        assert!(clock.now() >= first);
    }
}
