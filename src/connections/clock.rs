//! The performance counter, which orders trace events and dates the samples
//! that cross the pipe.

use std::{io, time::Duration};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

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
    pub(crate) fn new() -> io::Result<Self> {
        let (mut epoch, mut frequency) = (0, 0);
        // SAFETY: Both native outputs point to live exclusively borrowed i64s.
        unsafe {
            QueryPerformanceFrequency(&mut frequency)
                .map_err(|error| io::Error::other(error.to_string()))?;
            QueryPerformanceCounter(&mut epoch)
                .map_err(|error| io::Error::other(error.to_string()))?;
        }
        if frequency <= 0 {
            return Err(io::Error::other("Invalid performance-counter frequency"));
        }
        Ok(Self { epoch, frequency })
    }

    pub(crate) fn now(self) -> io::Result<Duration> {
        let mut ticks = 0;
        // SAFETY: Native output points to a live exclusively borrowed i64.
        unsafe { QueryPerformanceCounter(&mut ticks) }
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.at(ticks)
            .ok_or_else(|| io::Error::other("Performance counter preceded its epoch"))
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
        let clock = Clock::new().unwrap();
        let first = clock.now().unwrap();
        assert!(clock.now().unwrap() >= first);
    }
}
