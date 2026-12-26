//! The PC's total speeds from the counters of its network adapters. Unlike the
//! trace of each connection, Windows gives them without administrator rights.

use std::{collections::HashMap, io, time::Duration};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};

use super::{Bytes, Rates};

/// The bytes that each adapter has carried, by its LUID.
type Counters = HashMap<u64, Bytes>;

/// Measures from one sample to the next.
#[derive(Default)]
pub(super) struct Adapters {
    last: Option<(Duration, Counters)>,
}

impl Adapters {
    /// The speeds since the sample before; none for the first one.
    pub fn sample(&mut self, now: Duration) -> io::Result<Option<Rates>> {
        let counters = read()?;
        let rates = self
            .last
            .as_ref()
            .and_then(|(at, before)| carried(before, &counters).rates(now.saturating_sub(*at)));
        self.last = Some((now, counters));
        Ok(rates)
    }
}

/// The bytes between two readings. An adapter that is new, or that started to
/// count again, has nothing to compare with yet.
fn carried(before: &Counters, after: &Counters) -> Bytes {
    let mut total = Bytes::default();
    for (adapter, now) in after {
        if let Some(then) = before.get(adapter)
            && let Some(received) = now.received.checked_sub(then.received)
            && let Some(sent) = now.sent.checked_sub(then.sent)
        {
            total.received += received;
            total.sent += sent;
        }
    }
    total
}

fn read() -> io::Result<Counters> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows allocates the table and stores its address here.
    let status = unsafe { GetIfTable2(&mut table) };
    if status.is_err() {
        return Err(io::Error::from_raw_os_error(status.0 as i32));
    }
    // SAFETY: The call succeeded, so the table holds this many rows. They are
    // copied before it is freed, once.
    unsafe {
        let rows = std::slice::from_raw_parts(
            (&raw const (*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        let counters = rows
            .iter()
            .filter(|row| hardware(row))
            .map(|row| {
                let bytes = Bytes {
                    received: row.InOctets,
                    sent: row.OutOctets,
                };
                (row.InterfaceLuid.Value, bytes)
            })
            .collect();
        FreeMibTable(table.cast());
        Ok(counters)
    }
}

/// Whether the row is a real adapter. What a VPN or a filter carries passes a
/// real adapter too, and would count twice.
fn hardware(row: &MIB_IF_ROW2) -> bool {
    const HARDWARE: u8 = 1 << 0;
    const FILTER: u8 = 1 << 1;
    row.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER) == HARDWARE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_adapters_that_kept_counting_add_to_the_total() {
        let bytes = |received, sent| Bytes { received, sent };
        let before = Counters::from([(1, bytes(100, 10)), (2, bytes(500, 50))]);
        let after = Counters::from([
            (1, bytes(300, 40)),
            (2, bytes(7, 7)),
            (3, bytes(9000, 9000)),
        ]);
        assert_eq!(carried(&before, &after), bytes(200, 30));
    }

    #[test]
    fn native_adapters_give_speeds_from_the_second_sample_on() {
        let mut adapters = Adapters::default();
        assert_eq!(adapters.sample(Duration::from_secs(1)).unwrap(), None);
        let rates = adapters.sample(Duration::from_secs(2)).unwrap().unwrap();
        assert!(rates.received >= 0.0 && rates.sent >= 0.0);
    }
}
