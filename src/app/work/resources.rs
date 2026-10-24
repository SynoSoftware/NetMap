use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        },
        Threading::{
            ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetCurrentProcess, GetProcessTimes,
        },
    },
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Usage {
    pub memory: Option<u64>,
    pub cpu: Option<f64>,
}

#[derive(Default)]
pub(crate) struct Sampler {
    previous: Option<(Instant, u64)>,
}

impl Sampler {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Worker-only; sampling reads this NetMap process, without opening handles
    /// or allocating storage. Memory is private committed bytes, not working set.
    pub(crate) fn sample(&mut self) -> Usage {
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: The pseudo handle names this process. EX extends the counter
        // prefix; cb describes its complete initialized, writable storage.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: The process pseudo handle and initialized counter storage are
        // live for the call. No native pointer is retained.
        let memory = unsafe {
            K32GetProcessMemoryInfo(
                process,
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
                memory.cb,
            )
        }
        .as_bool()
        .then_some(memory.PrivateUsage as u64);
        // SAFETY: All outputs are exclusively borrowed initialized FILETIMEs;
        // the process pseudo handle needs no close. Exit time is not inspected.
        let times =
            unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) };
        let at = Instant::now();
        let total = times
            .ok()
            .and_then(|()| ticks(kernel).checked_add(ticks(user)));
        // SAFETY: ALL_PROCESSOR_GROUPS requests the current machine's complete
        // active logical-processor count; this native query owns no resources.
        let processors = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
        let cpu = total.and_then(|total| {
            self.previous.and_then(|(previous_at, previous)| {
                percentage(previous, total, at.duration_since(previous_at), processors)
            })
        });
        self.previous = total.map(|total| (at, total));
        Usage { memory, cpu }
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwLowDateTime) | u64::from(time.dwHighDateTime) << 32
}

fn percentage(previous: u64, current: u64, elapsed: Duration, processors: u32) -> Option<f64> {
    if elapsed.is_zero() || processors == 0 {
        return None;
    }
    let seconds = current.checked_sub(previous)? as f64 / 10_000_000.0;
    Some((seconds / elapsed.as_secs_f64() / f64::from(processors) * 100.0).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percentage_uses_all_logical_processors_and_rejects_counter_reset() {
        assert_eq!(
            percentage(10, 20_000_010, Duration::from_secs(2), 2),
            Some(50.0)
        );
        assert_eq!(
            percentage(10, 40_000_010, Duration::from_secs(2), 2),
            Some(100.0)
        );
        assert_eq!(percentage(10, 9, Duration::from_secs(2), 2), None);
        assert_eq!(percentage(10, 20, Duration::ZERO, 2), None);
        assert_eq!(percentage(10, 20, Duration::from_secs(2), 0), None);
    }
}
