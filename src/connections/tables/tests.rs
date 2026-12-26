use super::*;
use std::{
    net::{TcpListener, TcpStream},
    time::Instant,
};

fn ipv4(state: u32) -> Vec<u8> {
    ipv4_of(state, 42)
}

fn ipv4_of(state: u32, pid: u32) -> Vec<u8> {
    [
        1,
        state,
        u32::from_ne_bytes([192, 0, 2, 1]),
        u32::from(50000_u16.to_be()),
        u32::from_ne_bytes([198, 51, 100, 2]),
        u32::from(443_u16.to_be()),
        pid,
    ]
    .into_iter()
    .flat_map(u32::to_ne_bytes)
    .collect()
}

#[test]
fn ipv4_network_order_endpoints_are_preserved() {
    let rows = decode(AF_INET.0 as u32, &ipv4(5)).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].tuple.local,
        Endpoint::new("192.0.2.1:50000".parse().unwrap())
    );
    assert_eq!(
        rows[0].tuple.remote,
        Endpoint::new("198.51.100.2:443".parse().unwrap())
    );
    assert_eq!(rows[0].phase, Phase::Open);
}

#[test]
fn ipv6_scopes_and_ports_are_decoded_from_network_order() {
    let mut bytes = 1_u32.to_ne_bytes().to_vec();
    bytes.extend("fe80::1".parse::<Ipv6Addr>().unwrap().octets());
    bytes.extend(3_u32.to_be_bytes());
    bytes.extend(u32::from(50000_u16.to_be()).to_ne_bytes());
    bytes.extend("fe80::2".parse::<Ipv6Addr>().unwrap().octets());
    bytes.extend(4_u32.to_be_bytes());
    bytes.extend(u32::from(443_u16.to_be()).to_ne_bytes());
    bytes.extend(5_u32.to_ne_bytes());
    bytes.extend(42_u32.to_ne_bytes());
    let rows = decode(AF_INET6.0 as u32, &bytes).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].tuple.local,
        Endpoint::new("[fe80::1%3]:50000".parse().unwrap())
    );
    assert_eq!(
        rows[0].tuple.remote,
        Endpoint::new("[fe80::2%4]:443".parse().unwrap())
    );
}

#[test]
fn rows_that_are_no_connection_are_left_out_and_keep_the_others() {
    // A listener, closed rows, and states that Windows does not document here.
    for state in [1, 2, 12, 13, 100] {
        let mut bytes = ipv4(state);
        bytes[..4].copy_from_slice(&2_u32.to_ne_bytes());
        bytes.extend(&ipv4(5)[4..]);
        assert_eq!(decode(AF_INET.0 as u32, &bytes).unwrap().len(), 1);
    }
    // Windows names no owner once both sides have closed the connection.
    assert!(
        decode(AF_INET.0 as u32, &ipv4_of(11, 0))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn each_native_state_has_its_phase() {
    let phase = |state| decode(AF_INET.0 as u32, &ipv4(state)).unwrap()[0].phase;
    for (states, expected) in [
        (&[3, 4][..], Phase::Opening),
        (&[5, 8], Phase::Open),
        (&[6, 7, 9, 10, 11], Phase::Closing),
    ] {
        for &state in states {
            assert_eq!(phase(state), expected);
        }
    }
}

#[test]
fn truncated_or_impossible_native_counts_are_rejected() {
    let bytes = ipv4(5);
    for length in [0, 3, 4, bytes.len() - 1] {
        assert!(decode(AF_INET.0 as u32, &bytes[..length]).is_err());
    }
    let mut oversized = bytes;
    oversized[..4].copy_from_slice(&u32::MAX.to_ne_bytes());
    assert!(decode(AF_INET.0 as u32, &oversized).is_err());
    assert!(decode(0, &0_u32.to_ne_bytes()).is_err());
    assert!(
        decode(AF_INET6.0 as u32, &0_u32.to_ne_bytes())
            .unwrap()
            .is_empty()
    );
}

#[test]
#[ignore = "Reads Windows TCP tables with owned IPv4/IPv6 loopback sockets"]
fn native_capture_finds_both_idle_endpoints_and_excludes_their_listeners() {
    let mut sockets = Vec::new();
    for address in ["127.0.0.1:0", "[::1]:0"] {
        let listener = TcpListener::bind(address).unwrap();
        let client =
            TcpStream::connect_timeout(&listener.local_addr().unwrap(), Duration::from_secs(2))
                .unwrap();
        let (server, _) = listener.accept().unwrap();
        sockets.push((listener, client, server));
    }
    let epoch = Instant::now();
    let table = read(|| epoch.elapsed());
    assert!(table.complete, "Native table capture failed");
    assert!(table.capture.end >= table.capture.begin);
    for (listener, client, server) in &sockets {
        for socket in [client, server] {
            let local = Endpoint::new(socket.local_addr().unwrap());
            let remote = Endpoint::new(socket.peer_addr().unwrap());
            assert_eq!(
                table
                    .rows
                    .iter()
                    .filter(|row| {
                        row.tuple == Tuple { local, remote } && row.phase == Phase::Open
                    })
                    .count(),
                1
            );
        }
        let local = Endpoint::new(listener.local_addr().unwrap());
        // The accepted server shares the listener's local endpoint. It is the
        // one connection that should remain after the listener is excluded.
        assert_eq!(
            table
                .rows
                .iter()
                .filter(|row| row.tuple.local == local)
                .count(),
            1
        );
    }
}
