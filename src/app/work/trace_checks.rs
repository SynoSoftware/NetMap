use super::*;
use crate::connections::{
    Bytes, Collector, Coverage, Endpoint, Highlight, Life, Protocol,
    clock::Clock,
    etw::{Fact, Kind, Session},
};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
};
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        },
        Threading::{GetProcessHandleCount, GetProcessTimes},
    },
};

type Key = (Protocol, Endpoint, Endpoint);

#[derive(Clone, Copy)]
struct ProcessResources {
    private_bytes: usize,
    working_set_bytes: usize,
    cpu_100ns: u64,
    handles: u32,
}

impl ProcessResources {
    fn read() -> io::Result<Self> {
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
        let mut handles = 0;
        // SAFETY: The pseudo handle names this test process. EX extends the
        // counter prefix; cb describes its complete initialized writable storage.
        unsafe {
            let process = GetCurrentProcess();
            GetProcessMemoryInfo(
                process,
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
                memory.cb,
            )
            .map_err(|error| io::Error::other(error.to_string()))?;
            GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user)
                .map_err(|error| io::Error::other(error.to_string()))?;
            GetProcessHandleCount(process, &mut handles)
                .map_err(|error| io::Error::other(error.to_string()))?;
        }
        let ticks =
            |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        Ok(Self {
            private_bytes: memory.PrivateUsage,
            working_set_bytes: memory.WorkingSetSize,
            cpu_100ns: ticks(kernel) + ticks(user),
            handles,
        })
    }

    fn report(self, phase: &str, baseline: Self, started: Instant) {
        eprintln!(
            "CollectorResource={{\"phase\":\"{phase}\",\"elapsed_ms\":{},\"private_bytes\":{},\"working_set_bytes\":{},\"cpu_100ns\":{},\"handles\":{},\"private_delta_bytes\":{},\"working_set_delta_bytes\":{},\"cpu_delta_100ns\":{},\"handles_delta\":{}}}",
            started.elapsed().as_millis(),
            self.private_bytes,
            self.working_set_bytes,
            self.cpu_100ns,
            self.handles,
            self.private_bytes as i128 - baseline.private_bytes as i128,
            self.working_set_bytes as i128 - baseline.working_set_bytes as i128,
            self.cpu_100ns - baseline.cpu_100ns,
            i64::from(self.handles) - i64::from(baseline.handles)
        );
    }
}

fn sample_resources(
    phase: &str,
    baseline: ProcessResources,
    peak: &mut ProcessResources,
    started: Instant,
) -> io::Result<()> {
    let sample = ProcessResources::read()?;
    peak.private_bytes = peak.private_bytes.max(sample.private_bytes);
    peak.working_set_bytes = peak.working_set_bytes.max(sample.working_set_bytes);
    peak.cpu_100ns = peak.cpu_100ns.max(sample.cpu_100ns);
    peak.handles = peak.handles.max(sample.handles);
    sample.report(phase, baseline, started);
    Ok(())
}

fn trace_resources(phase: &str, collector: &mut Collector, observations: usize) -> io::Result<()> {
    let statistics = collector.trace_statistics()?;
    eprintln!(
        "CollectorTraceResource={{\"phase\":\"{phase}\",\"retained_published_observations\":{observations},\"etw_buffers\":{},\"etw_buffer_kib\":{},\"etw_reported_buffer_bytes\":{}}}",
        statistics.buffers,
        statistics.buffer_kib,
        u64::from(statistics.buffers) * u64::from(statistics.buffer_kib) * 1024
    );
    Ok(())
}

fn external_workload() -> io::Result<Option<(Key, Bytes)>> {
    // The person who runs the check must ask for traffic to the internet.
    if std::env::var_os("NETMAP_TRACE_EXTERNAL").is_none_or(|value| value != "1") {
        return Ok(None);
    }
    // A small, public HEAD request exercises the physical receive path without
    // TLS bookkeeping or DNS timing in the byte-conservation assertion.
    let mut socket =
        TcpStream::connect_timeout(&"1.1.1.1:80".parse().unwrap(), Duration::from_secs(2))?;
    let key = (
        Protocol::Tcp,
        Endpoint::new(socket.local_addr()?),
        Endpoint::new(socket.peer_addr()?),
    );
    let request = b"HEAD / HTTP/1.1\r\nHost: one.one.one.one\r\nConnection: close\r\n\r\n";
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    socket.write_all(request)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut received = 0_u64;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "External TCP response timed out",
            ));
        }
        socket.set_read_timeout(Some(remaining))?;
        let mut buffer = [0; 1024];
        let length = socket.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        received += length as u64;
        if received > 16384 {
            return Err(io::Error::other(
                "External HEAD response exceeded its bound",
            ));
        }
    }
    if received == 0 {
        return Err(io::Error::other("External TCP response was empty"));
    }
    let bytes = Bytes {
        received,
        sent: request.len() as u64,
    };
    eprintln!("ExternalWorkload: bytes={bytes:?}");
    Ok(Some((key, bytes)))
}

fn workload(address: &str) -> io::Result<Vec<(Key, Bytes)>> {
    let listener = TcpListener::bind(address)?;
    let mut client = TcpStream::connect_timeout(&listener.local_addr()?, Duration::from_secs(2))?;
    let (mut server, _) = listener.accept()?;
    for socket in [&client, &server] {
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    }
    let tcp = (
        Protocol::Tcp,
        Endpoint::new(client.local_addr()?),
        Endpoint::new(client.peer_addr()?),
    );
    client.write_all(&[1; 4096])?;
    server.read_exact(&mut [0; 4096])?;
    server.write_all(&[2; 2048])?;
    client.read_exact(&mut [0; 2048])?;
    drop(client);
    drop(server);
    drop(listener);

    let server = UdpSocket::bind(address)?;
    let client = UdpSocket::bind(address)?;
    for socket in [&client, &server] {
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    }
    client.send_to(&[3; 777], server.local_addr()?)?;
    let (_, sender) = server.recv_from(&mut [0; 1024])?;
    server.send_to(&[4; 333], sender)?;
    client.recv_from(&mut [0; 1024])?;
    let udp = (
        Protocol::Udp,
        Endpoint::new(client.local_addr()?),
        Endpoint::new(server.local_addr()?),
    );
    Ok(vec![
        (
            tcp,
            Bytes {
                received: 2048,
                sent: 4096,
            },
        ),
        (
            (tcp.0, tcp.2, tcp.1),
            Bytes {
                received: 4096,
                sent: 2048,
            },
        ),
        (
            udp,
            Bytes {
                received: 333,
                sent: 777,
            },
        ),
        (
            (udp.0, udp.2, udp.1),
            Bytes {
                received: 777,
                sent: 333,
            },
        ),
    ])
}

#[derive(Default)]
struct Captured {
    bytes: HashMap<Key, Bytes>,
    opened: HashSet<Key>,
    closed: HashSet<Key>,
    latest: Duration,
}

impl Captured {
    fn accept(&mut self, fact: Fact) {
        let key = (fact.protocol, fact.tuple.local, fact.tuple.remote);
        self.latest = self.latest.max(fact.at);
        match fact.kind {
            Kind::Opened => {
                self.opened.insert(key);
            }
            Kind::Closed => {
                self.closed.insert(key);
            }
            Kind::Transfer(bytes) => {
                let total = self.bytes.entry(key).or_default();
                total.received += bytes.received;
                total.sent += bytes.sent;
            }
        }
    }
}

#[test]
#[ignore = "Starts an owned eight-second system ETW trace; requires tracing rights"]
fn native_trace_preserves_loopback_bytes_raw_qpc_and_callback_lifetime() -> io::Result<()> {
    let started = Instant::now();
    let clock = Clock::new();
    let mut session = Session::start()?;
    eprintln!("OwnedTraceName={}", session.trace_name());
    let (consumer, control) = session.consumer(clock)?;
    let (finished, completion) = mpsc::sync_channel(1);
    let mut work = Work::new();
    work.spawn("NetMap trace check", move || {
        let _ = finished.try_send(consumer.run());
    })?;
    // Even failed workloads finish the owned session and wait off-UI for its
    // registered consumer before propagating the failure to the test harness.
    let mut captured = Captured::default();
    let expected = (|| -> io::Result<_> {
        let mut expected = workload("127.0.0.1:0")?;
        expected.extend(workload("[::1]:0")?);
        expected.extend(external_workload()?);
        while started.elapsed() < Duration::from_secs(8) {
            for fact in control.take() {
                captured.accept(fact);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(expected)
    })();
    let live_statistics = session.statistics();
    let closed = control.close();
    let stopped = session.stop();
    work.finish(Duration::from_secs(5));
    for fact in control.take() {
        captured.accept(fact);
    }
    closed?;
    let statistics = stopped?;
    let live_statistics = live_statistics?;
    completion
        .try_recv()
        .map_err(|_| io::Error::other("Trace consumer did not report completion"))??;
    for (key, bytes) in expected? {
        assert_eq!(
            captured.bytes.get(&key),
            Some(&bytes),
            "Directional transport bytes differ"
        );
        if key.0 == Protocol::Tcp {
            assert!(captured.opened.contains(&key), "Missing TCP opening");
            assert!(captured.closed.contains(&key), "Missing TCP close");
        }
    }
    assert!(captured.latest > Duration::ZERO && captured.latest <= clock.now());
    assert_eq!(control.lost(), 0);
    assert_eq!(statistics.events_lost, 0);
    assert_eq!(statistics.buffers_lost, 0);
    assert!(live_statistics.buffers > 0 && live_statistics.buffer_kib > 0);
    eprintln!(
        "Owned IPv4/IPv6 TCP+UDP facts verified; raw QPC valid; {} buffers x {} KiB; consumer returned, owned session stopped",
        live_statistics.buffers, live_statistics.buffer_kib
    );
    Ok(())
}

#[test]
#[ignore = "Starts an owned eight-second system ETW collector; requires tracing rights"]
fn native_collector_preserves_short_connections_directional_bytes_and_rates() -> io::Result<()> {
    let started = Instant::now();
    let baseline = ProcessResources::read()?;
    let mut peak = baseline;
    eprintln!(
        "CollectorResourceScope={{\"process_id\":{},\"process\":\"Current test process: harness, collector, consumer and controlled workload\",\"excluded\":\"UI, MMDB and GPU are not loaded or measured\",\"baseline\":\"Before Collector construction\",\"peak\":\"Independent maxima at startup, after workload and publications; not a continuous or isolated allocation peak\",\"observations\":\"Whole-PC retained published observations, not allocation bytes\",\"etw\":\"Owned session live buffer count times reported buffer size; not kernel-private memory\"}}",
        std::process::id()
    );
    baseline.report("baseline", baseline, started);
    let (mut collector, consumer) = Collector::new();
    let consumer = consumer.ok_or_else(|| io::Error::other("Tracing rights unavailable"))?;
    eprintln!("OwnedTraceName={}", collector.trace_name().unwrap());
    let (finished, completion) = mpsc::sync_channel(1);
    let mut work = Work::new();
    work.spawn("NetMap collector check", move || {
        let _ = finished.try_send(consumer.run());
    })?;
    // Test assertions can panic too; finish native consumption before unwinding
    // the harness, just as we do for an I/O failure.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> io::Result<()> {
        let highlight = Highlight {
            bright: Duration::from_secs(10),
            fade: Duration::from_secs(20),
        };
        let initial = collector.sample(highlight);
        trace_resources(
            "startup",
            &mut collector,
            initial.snapshot.observations.len(),
        )?;
        drop(initial);
        sample_resources("startup", baseline, &mut peak, started)?;
        let mut expected = workload("127.0.0.1:0")?;
        expected.extend(workload("[::1]:0")?);
        expected.extend(external_workload()?);
        sample_resources("after_workload", baseline, &mut peak, started)?;
        let mut totals = HashMap::<Key, Bytes>::new();
        let mut identities = HashMap::new();
        let mut ended = HashSet::new();
        let mut measured = false;
        let mut coverage = Coverage::WarmingUp;
        while started.elapsed() < Duration::from_secs(8) {
            if let Some(publication) = collector.collect(|| highlight) {
                let snapshot = &publication.snapshot;
                trace_resources("publication", &mut collector, snapshot.observations.len())?;
                sample_resources("publication", baseline, &mut peak, started)?;
                coverage = snapshot.coverage;
                eprintln!("CollectorSample={coverage:?}; bytes={:?}", snapshot.bytes);
                for row in snapshot.observations.iter() {
                    let protocol = match row.life {
                        Life::Tcp | Life::EndedTcp => Protocol::Tcp,
                        Life::Udp { .. } | Life::ExpiredUdp { .. } => Protocol::Udp,
                        Life::ObservedTraffic { protocol, .. } => protocol,
                    };
                    let key = (protocol, row.tuple.local, row.tuple.remote);
                    if expected.iter().any(|(expected, _)| *expected == key) {
                        let total = totals.entry(key).or_default();
                        total.received += row.bytes.received;
                        total.sent += row.bytes.sent;
                        assert_eq!(
                            *identities.entry(key).or_insert(row.id),
                            row.id,
                            "One connection changed identity"
                        );
                        if row.life == Life::EndedTcp {
                            ended.insert(key);
                        }
                        measured |= row.bytes.active() && row.rates.is_some();
                    }
                }
            }
            thread::sleep(collector.wait());
        }
        assert_eq!(coverage, Coverage::Complete);
        for (key, bytes) in expected {
            assert_eq!(
                totals.get(&key),
                Some(&bytes),
                "Collector transport byte conservation failed: {key:?}"
            );
            if key.0 == Protocol::Tcp {
                assert!(ended.contains(&key), "Short TCP lifetime disappeared");
            }
        }
        assert!(
            measured,
            "No measured directional rates reached publication"
        );
        Ok(())
    }));
    drop(collector);
    work.finish(Duration::from_secs(5));
    drop(work);
    peak.report("sampled_peak", baseline, started);
    let after_cleanup = ProcessResources::read().map(|sample| {
        sample.report("after_cleanup", baseline, started);
    });
    completion
        .try_recv()
        .map_err(|_| io::Error::other("Collector consumer did not return"))??;
    after_cleanup?;
    match result {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
