//! The cover with no flag (T-3693): `podrelay serve` shows the built-in site
//! at `/` with a plain `Server` and no word that names a protocol, and a
//! client with a token still reaches the roads. The daemon of the test is
//! the one that the binary builds with no cover flag.

#![cfg(unix)]

mod cover_rig;

use cover_rig::{ROLE, credential_for, exporter, header, local, start_default, target, token, upgrade_on};
use pod_relay_core::ssh::routes::{self, Reach};

/// The words that no public answer of a default daemon holds.
const WORDS: [&str; 14] = [
    "ssh",
    "relay",
    "derp",
    "iroh",
    "websocket",
    "token",
    "tunnel",
    "proxy",
    "forward",
    "podssh",
    "podrelay",
    "podutils",
    "podcrates",
    "contract",
];

/// `GET /` answers the site, and no body or head of a path of the table
/// names a protocol, a road or the contract. The `Server` is one plain word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_default_daemon_answers_a_site_with_no_protocol_word() {
    let rig = start_default("site").await;
    let (status, head, body) = rig.ask(ROLE, "GET", "/", "").await;
    assert_eq!(status, 200, "{head}");
    assert_eq!(header(&head, "Server").as_deref(), Some(pod_cover::NEUTRAL_SERVER));
    assert!(!body.is_empty());
    let mut paths = vec!["/", "/index.html", "/robots.txt", "/no-such-page", "/derp", "/relays.json"];
    // The open mint answers its own 405 to a GET, with no `Server` (T-3712).
    paths.extend(routes::ROUTES.iter().filter(|route| route.reach != Reach::Open).map(|route| route.example));
    for path in paths {
        for host in [ROLE, "other.example"] {
            let (_, head, body) = rig.ask(host, "GET", path, "").await;
            let text = format!("{head}\n{body}").to_ascii_lowercase();
            for word in WORDS {
                // The `Connection: Upgrade` line of a road's own answer is not
                // the cover's; the cover never upgrades.
                assert!(!text.contains(word), "{host} {path} holds {word}: {text}");
            }
            assert_eq!(header(&head, "Server").as_deref(), Some(pod_cover::NEUTRAL_SERVER), "{host} {path}");
        }
    }
}

/// With no control socket the documents and the probes are off the public
/// listener: each answers the site's 404.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_documents_stay_off_the_public_listener() {
    let rig = start_default("documents").await;
    for path in ["/health", "/llms.txt", "/relays.json", "/trace", "/v1/probe/drip"] {
        let (status, head, body) = rig.ask(ROLE, "GET", path, "").await;
        assert_eq!(status, 404, "{path}: {head}");
        assert!(body.contains("Not Found"), "{path}: {body}");
    }
    let (status, _) = local(&rig.socket, "GET", "/health", "").await;
    assert_eq!(status, 200, "the owner's socket of the test serves them");
}

/// A client with a token reaches the roads under the default cover: the
/// mint, the credential of the delegate road, and the upgrade of a tunnel;
/// without the credential the upgrade gets the site's 404.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_with_a_token_still_reaches_the_roads() {
    let rig = start_default("roads").await;
    let (status, _, body) = rig.ask(ROLE, "POST", "/v1/mint", "Content-Length: 2\r\n\r\n{}").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"token\""), "{body}");

    let path = format!("/connect/127.0.0.1/{}", target().await);
    let tls = rig.visit().await;
    let (status, head) = upgrade_on(tls, &token(), None, &path).await;
    assert_eq!(status, 404, "no credential: {head}");
    assert!(!head.to_ascii_lowercase().contains("upgrade"), "{head}");

    let tls = rig.visit().await;
    let credential = credential_for(&rig.cover, &exporter(&tls));
    let (status, head) = upgrade_on(tls, &token(), Some(&credential), &path).await;
    assert_eq!(status, 101, "{head}");
}
