//! The cover site of the daemon's name (podssh's `relay_serve_cover.rs` and
//! `relay_serve_cover_credential.rs`), on the loopback: the site and its own
//! 404, the documents and the probes on the owner's socket, the mint under a
//! cover, every route of the table without a credential, and the cleartext
//! road. The TLS is a leaf of the test's; the site is a tree of the test's.

#![cfg(unix)]

mod cover_rig;

use cover_rig::{ROLE, SERVER, Tree, header, local, start};
use pod_relay_core::ssh::routes::{self, Reach, Served};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The page, an asset, `robots.txt` and the site's own 404, with the
/// configured `Server`; an unknown `Host`, a traversal and a document each
/// get the site's 404, and no unauthenticated body names the relay.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cover_name_serves_the_site_and_an_unknown_name_its_own_404() {
    let rig = start("site", Tree::new("site")).await;
    let (status, head, body) = rig.ask(ROLE, "GET", "/", "").await;
    assert_eq!(status, 200, "{head}");
    assert_eq!(header(&head, "Server").as_deref(), Some(SERVER));
    assert!(body.contains("<h1>Example</h1>"), "{body}");

    let (status, head, body) = rig.ask(ROLE, "GET", "/assets/style.css", "").await;
    assert_eq!(status, 200, "{head}");
    assert_eq!(header(&head, "Content-Type").as_deref(), Some("text/css; charset=utf-8"));
    assert!(body.contains("color: #222"), "{body}");

    let (status, _, body) = rig.ask(ROLE, "GET", "/robots.txt", "").await;
    assert_eq!(status, 200);
    assert!(body.contains("User-agent"));

    // The site's own 404 page, not the relay's.
    for (host, path) in [("unknown.example", "/"), (ROLE, "/no-such-page"), (ROLE, "/health")] {
        let (status, _, body) = rig.ask(host, "GET", path, "").await;
        assert_eq!(status, 404, "{host} {path}");
        assert!(body.contains("<h1>Not here</h1>"), "{host} {path}: {body}");
    }
    // A traversal is no file of the site.
    for path in ["/../etc/passwd", "/%2e%2e/etc/passwd", "/assets/../../etc/passwd"] {
        let (status, _, body) = rig.ask(ROLE, "GET", path, "").await;
        assert_eq!(status, 404, "{path}: the site's 404, never a file outside it");
        assert!(!body.contains("root:"), "{path}: {body}");
    }
    // Each unauthenticated body of the site is the site's: no name of the
    // relay, its version or its contract.
    let contract = pod_relay_core::contract::ssh::VERSION;
    let paths =
        ["/", "/assets/style.css", "/robots.txt", "/no-such-page", "/health", "/relays.json", "/trace", "/derp"];
    for path in paths {
        let (_, _, body) = rig.ask(ROLE, "GET", path, "").await;
        let lower = body.to_ascii_lowercase();
        for word in ["podssh", "podrelay", "podutils", "podcrates", "contract", contract] {
            assert!(!lower.contains(word), "{path} names {word}: {body}");
        }
    }
}

/// Under a cover the documents and the probes leave the public listener,
/// and the owner's socket answers them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_documents_move_to_the_owners_socket() {
    let rig = start("docs", Tree::new("docs")).await;
    for path in ["/health", "/relays.json", "/trace", "/llms-full.txt", "/v1/probe/drip", "/v1/probe/anything"] {
        let (status, _, body) = rig.ask(ROLE, "GET", path, "").await;
        assert_eq!(status, 404, "{path} on the public listener: the site's 404");
        assert!(body.contains("<h1>Not here</h1>"), "{path}: {body}");
    }
    let (status, body) = local(&rig.socket, "GET", "/health", "").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"service\""), "{body}");
    let (status, body) = local(&rig.socket, "GET", "/relays.json", "").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"limits\""), "{body}");
    let (status, body) = local(&rig.socket, "GET", "/llms-full.txt", "").await;
    assert_eq!(status, 200);
    assert!(body.contains(pod_relay_core::contract::ssh::VERSION), "the contract, kept on the socket alone");
    let (status, body) = local(&rig.socket, "GET", "/trace", "").await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = local(&rig.socket, "GET", "/v1/probe/drip", "").await;
    assert_eq!(status, 200, "/v1/probe/drip: {body}");
    let (status, body) = local(&rig.socket, "POST", "/v1/probe/anything", "{}").await;
    assert_eq!(status, 200, "/v1/probe/anything: {body}");
    let (status, _) = local(&rig.socket, "GET", "/no-such-page", "").await;
    assert_eq!(status, 404);
    assert_eq!(rig.cover.name, ROLE);
}

/// Under a cover the mint takes a POST with a body alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_mint_is_a_post_with_a_body_alone() {
    let rig = start("mint", Tree::new("mint")).await;
    let (status, head, _) = rig.ask(ROLE, "GET", "/v1/mint", "").await;
    assert_eq!(status, 405, "{head}");
    assert_eq!(header(&head, "Allow").as_deref(), Some("POST"));
    let (status, _, body) = rig.ask(ROLE, "POST", "/v1/mint", "Content-Length: 0\r\n").await;
    assert_eq!(status, 400, "{body}");
    let (status, head, body) = rig.ask(ROLE, "POST", "/v1/mint", "Content-Length: 2\r\n\r\n{}").await;
    assert_eq!(status, 200, "{head} {body}");
    assert!(body.contains("\"token\""), "{body}");
}

/// One unauthenticated request to every row of the table of the routes gets
/// the site's exact 404, the mint aside because it is the one open route. A
/// row added to the table is reached by this test.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_route_is_the_sites_404_under_a_cover() {
    let rig = start("routes", Tree::new("routes")).await;
    let mut checked = 0;
    for route in routes::ROUTES {
        // DERP and iroh are no roads under a cover: their paths are the
        // site's, the page or its 404, as each path of no road.
        let road = routes::classify(route.method.as_str(), route.example, Served::default()).map(|r| r.id);
        let (status, head, body) = rig.ask(ROLE, route.method.as_str(), route.example, "").await;
        match (route.reach, road == Some(route.id)) {
            (Reach::Open, _) => assert_ne!(status, 404, "{} is the open route: {head}", route.example),
            (_, true) => {
                assert_eq!(status, 404, "{} {:?}: {head}", route.example, route.id);
                assert_eq!(header(&head, "Server").as_deref(), Some(SERVER), "{}", route.example);
                assert!(body.contains("<h1>Not here</h1>"), "{}: {body}", route.example);
            }
            (_, false) => assert!(!body.to_ascii_lowercase().contains("relay"), "{}: {body}", route.example),
        }
        checked += 1;
    }
    assert_eq!(checked, routes::ROUTES.len());
}

/// The cleartext road beside TLS is the site too: a visitor without TLS
/// gets the page and the exact 404, never `/health`, a mint or a tunnel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_cleartext_road_is_the_site_under_a_cover() {
    let rig = start("cleartext", Tree::new("cleartext")).await;
    for (method, path, status, marker) in [
        ("GET", "/", 200, "<h1>Example</h1>"),
        ("GET", "/health", 404, "<h1>Not here</h1>"),
        ("POST", "/v1/mint?once=1", 404, "<h1>Not here</h1>"),
        ("GET", "/connect/127.0.0.1/22", 404, "<h1>Not here</h1>"),
    ] {
        let mut tcp = TcpStream::connect(("127.0.0.1", rig.port)).await.unwrap();
        let body = if method == "POST" { "Content-Length: 0\r\n\r\n" } else { "\r\n" };
        let request = format!("{method} {path} HTTP/1.1\r\nHost: {ROLE}\r\nConnection: close\r\n{body}");
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tokio::time::timeout(cover_rig::LIMIT, tcp.read_to_end(&mut answer)).await;
        let (got, head, body) = cover_rig::split(&answer);
        assert_eq!(got, status, "{path}: {head}");
        assert_eq!(header(&head, "Server").as_deref(), Some(SERVER), "{path}: {head}");
        assert!(body.contains(marker), "{path}: {body}");
    }
}
