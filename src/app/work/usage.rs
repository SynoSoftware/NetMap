//! How busy the processor is, and NetMap's part of that.

use crate::map::Usage;
use windows::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes},
};

/// Processor time since Windows started, in units of 100 ns.
#[derive(Clone, Copy)]
struct Times {
    all: u64,
    idle: u64,
    netmap: u64,
}

impl Times {
    fn read(helper: Option<HANDLE>) -> Option<Self> {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        // SAFETY: Windows fills the three local records.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        // SAFETY: Returns a constant that stands for this process.
        let own = process_time(unsafe { GetCurrentProcess() })?;
        Some(Self {
            // The kernel's time includes the idle time.
            all: ticks(kernel) + ticks(user),
            idle: ticks(idle),
            netmap: own + helper.and_then(process_time).unwrap_or(0),
        })
    }

    fn since(self, before: Self) -> Option<Usage> {
        let all = self.all.checked_sub(before.all).filter(|&all| all > 0)? as f64;
        let part = |ticks: u64| (ticks as f64 / all).min(1.0);
        Some(Usage {
            pc: 1.0 - part(self.idle.saturating_sub(before.idle)),
            netmap: part(self.netmap.saturating_sub(before.netmap)),
        })
    }
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process_time(process: HANDLE) -> Option<u64> {
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: Windows checks the handle and fills the four local records.
    unsafe { GetProcessTimes(process, &mut created, &mut ended, &mut kernel, &mut user) }.ok()?;
    Some(ticks(kernel) + ticks(user))
}

/// Measures from one sample to the next, always with the same helper.
#[derive(Default)]
pub(super) struct Meter {
    last: Option<Times>,
}

impl Meter {
    /// `helper` is the process that measures the speeds for NetMap.
    pub fn sample(&mut self, helper: Option<HANDLE>) -> Option<Usage> {
        let now = Times::read(helper)?;
        now.since(self.last.replace(now)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_is_the_part_of_the_time_between_two_samples() {
        let before = Times {
            all: 1000,
            idle: 900,
            netmap: 50,
        };
        let after = Times {
            all: 3000,
            idle: 2400,
            netmap: 118,
        };
        let usage = after.since(before).unwrap();
        assert_eq!(usage.to_string(), "CPU 25% · NetMap 3.4%");
        assert_eq!(after.since(after), None);
    }

    #[test]
    fn native_times_give_parts_of_the_whole() {
        let before = Times::read(None).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let usage = Times::read(None).unwrap().since(before).unwrap();
        assert!((0.0..=1.0).contains(&usage.pc) && (0.0..=1.0).contains(&usage.netmap));
    }
}
