//! The first sequence numbers of a stack (T-4567, RFC 6528), read from the
//! SYNs that it sends: they rise for the same two ends, and the numbers of
//! some connections do not give the next one. In a test of its own, as the
//! unit tests of the crate give the stack a known key.

use std::net::SocketAddr;
use std::time::Duration;

use pod_netstack::stack::{NetStack, StackConfig};

const LIMIT: Duration = Duration::from_secs(5);

fn peer(port: u16) -> SocketAddr {
    SocketAddr::from(([10, 66, 0, 9], port))
}

fn stack() -> NetStack {
    NetStack::over_link(StackConfig { random_seed: 7, ..StackConfig::default() })
}

/// The number of the SYN of a connection from `from` to `to`, which then ends.
async fn first(net: &NetStack, from: u16, to: SocketAddr) -> u32 {
    let stream = net.connect_from(to, from).await.unwrap();
    let out = net.link_out();
    let number = async {
        loop {
            let packet = out.recv().await;
            // The RST of the last connection can be of the other family.
            if (packet[0] >> 4 == 4) != to.is_ipv4() {
                continue;
            }
            let tcp = &packet[if to.is_ipv4() { 20 } else { 40 }..];
            let of_this = tcp[..2] == from.to_be_bytes() && tcp[2..4] == to.port().to_be_bytes();
            // A SYN with no ACK.
            if of_this && tcp[13] & 0x12 == 0x02 {
                return u32::from_be_bytes(tcp[4..8].try_into().unwrap());
            }
        }
    };
    let number = tokio::time::timeout(LIMIT, number).await.expect("no SYN");
    stream.abort();
    // The abort frees the two ends for the next connection.
    let freed = async {
        while net.socket_count().0 > 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(LIMIT, freed).await.expect("the socket stays");
    number
}

/// Each number of the same two ends is behind the one before, by the ticks of
/// 4 us between them: an old segment is in no window of the new connection.
#[tokio::test]
async fn the_numbers_of_the_same_two_ends_rise() {
    let net = stack();
    for to in [peer(443), SocketAddr::from(([0xfd00, 0x66, 0, 0, 0, 0, 0, 9], 443))] {
        let start = std::time::Instant::now();
        let mut last = first(&net, 5000, to).await;
        for _ in 0..20 {
            let next = first(&net, 5000, to).await;
            let rise = next.wrapping_sub(last);
            let most = start.elapsed().as_micros() as u32 / 4 + 1000;
            assert!((1..=most).contains(&rise), "{last} then {next}, at most {most}");
            last = next;
        }
    }
}

/// The distance from one number to the next is the ticks between them for the
/// same two ends, and any number for others: a peer that sees its own numbers
/// learns nothing of the next connection. Two stacks with one seed differ, also
/// in their ephemeral ports.
#[tokio::test]
async fn the_numbers_of_other_ends_follow_from_nothing() {
    let (net, other) = (stack(), stack());
    let mut near = 0;
    let mut same = 0;
    let mut last = first(&net, 5000, peer(443)).await;
    for n in 0..32 {
        let (from, to) = if n % 2 == 0 { (5001 + n, peer(443)) } else { (5000, peer(444 + n)) };
        let next = first(&net, from, to).await;
        // One second of ticks to each side: 1 of 8590 random numbers.
        near += u32::from(next.wrapping_sub(last).wrapping_add(250_000) < 500_000);
        same += u32::from(first(&other, from, to).await.wrapping_sub(next).wrapping_add(250_000) < 500_000);
        last = next;
    }
    assert!(near <= 1, "{near} of 32 numbers follow the one before");
    assert!(same <= 1, "{same} of 32 numbers are the ones of another stack with the same seed");
    let mut ports = 0;
    for n in 0..8 {
        let (one, two) = (net.connect(peer(n + 1)).await.unwrap(), other.connect(peer(n + 1)).await.unwrap());
        ports += u32::from(one.local_addr() == two.local_addr());
    }
    assert!(ports <= 1, "{ports} of 8 ports are the ones of another stack with the same seed");
}
