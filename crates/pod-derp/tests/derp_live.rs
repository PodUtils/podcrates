//! The DERP road against Tailscale's servers for tailcat, live and short,
//! run by hand: a node and a client in this process, at the first server of
//! the fleet whose probe answers through the proxy of the environment, 64
//! KiB each way over one link with equal digests. podssh's ruling Q50 lets
//! the road use the fleet unasked. No throughput is measured here: through a
//! shared relay that measures its rate limit, and tailcat refuses its own
//! test of throughput through Tailscale's.
//!
//!     cargo test -p pod-derp --test derp_live -- --ignored

mod common;

use std::sync::Arc;
use std::time::Duration;

use pod_core::entropy::OsEntropy;
use pod_core::{Event, Events};
use pod_derp::conn::Setup;
use pod_derp::{Conn, Dialer, Names, Secret, Ticket, dial, servers};
use pod_identity::PublicKey;
use pod_ws::Trust;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SIZE: usize = 64 * 1024;
const LIMIT: Duration = Duration::from_secs(90);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live: Tailscale's servers for tailcat, through the proxy of the environment"]
async fn a_link_through_tailcat_s_fleet_carries_64_kib_each_way() {
    let ((way, client), trust) = (common::from_environment(), Trust::Default);
    let fleet = servers::fleet_with(true);
    let (home, missed) = servers::home(&fleet, &client, &trust).await;
    let home = home.unwrap_or_else(|| panic!("no server of the fleet answered its probe: {missed:?}"));
    eprintln!("home: {home} (missed: {missed:?})");
    let dial = dial::tls(way, trust);
    let say: Arc<dyn Events> = Arc::new(|event: Event| eprintln!("{event}"));
    let names = Names { user_agent: common::USER_AGENT.into(), ..Names::default() };
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let io = (dial)(&home).await.expect("TLS to the server");
    let setup = Setup { secret, serves: true, events: say.clone(), names: names.clone() };
    let node = Conn::start(home.clone(), io, setup).await;
    let node = node.expect("DERP's handshake with the node's key");
    let ticket = Ticket { node: PublicKey([0; 32]), derp: node.key(), server: home };
    // One live client login suffices to check the path of the ticket.
    let dialer = Dialer::new(&ticket, &[], dial, say, names).unwrap();
    let run = async {
        let (client, served) = tokio::join!(dialer.link(), node.accept());
        let (client, served) = (client.expect("the node answers"), served.expect("a link"));
        let up: Vec<u8> = (0..SIZE).map(|i| (i % 251) as u8).collect();
        let down: Vec<u8> = (0..SIZE).map(|i| (i % 241) as u8).collect();
        let (mut got_up, mut got_down) = (vec![0u8; SIZE], vec![0u8; SIZE]);
        let (mut client_r, mut client_w) = tokio::io::split(client);
        let (mut served_r, mut served_w) = tokio::io::split(served);
        tokio::join!(
            async { client_w.write_all(&up).await.expect("the client writes") },
            async { served_w.write_all(&down).await.expect("the node writes") },
            async { served_r.read_exact(&mut got_up).await.map(|_| ()).expect("the node reads") },
            async { client_r.read_exact(&mut got_down).await.map(|_| ()).expect("the client reads") },
        );
        assert_eq!(Sha256::digest(&got_up), Sha256::digest(&up));
        assert_eq!(Sha256::digest(&got_down), Sha256::digest(&down));
        // The node's acknowledgements of the client's last segments may still
        // be on their way when the reads end: each comes back through the
        // server, so a round trip is measured within a few of its own.
        let link = client_r.unsplit(client_w);
        let measured = tokio::time::timeout(Duration::from_secs(5), async {
            while link.round_trip().is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        assert!(measured.is_ok(), "no acknowledgement came back through the server in 5 s");
        eprintln!("round trip: {:?}", link.round_trip());
    };
    tokio::time::timeout(LIMIT, run).await.expect("in time");
    dialer.close().await;
    node.close();
}
