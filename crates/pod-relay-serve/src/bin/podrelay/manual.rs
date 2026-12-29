//! The exit codes and the manual of `podrelay`, from the command tree of
//! its parser, read by `pod_manual::clap`.

use pod_core::Class;
use pod_manual::{Example, Exit, Group, Manual, Var, VarGroup};

/// The daemon stopped at a signal, or the command wrote its text.
pub const EXIT_OK: i32 = 0;
/// A check of podrelay conform failed, or a required check was not seen.
pub const EXIT_FAILED: i32 = 1;
/// A usage error of the command line.
pub const EXIT_USAGE: i32 = 64;
/// A port cannot be bound, or ACME gave no certificate to serve.
pub const EXIT_UNAVAILABLE: i32 = 69;
/// A file of the flags cannot be read or is not valid.
pub const EXIT_CONFIG: i32 = 78;

/// The exit code of a failure of `class`.
pub fn code(class: Class) -> i32 {
    i32::from(class.exit_code())
}

fn facts() -> pod_manual::Facts {
    let exits = vec![
        Exit::new(EXIT_OK, "ok", "The daemon stopped at SIGTERM or SIGINT, or the command wrote its text."),
        Exit::new(EXIT_FAILED, "failed", "A check of podrelay conform failed, or a required check was not seen."),
        Exit::new(EXIT_USAGE, "usage", "A usage error of the command line."),
        Exit::new(EXIT_UNAVAILABLE, "unavailable", "A port cannot be bound, or ACME gave no certificate to serve."),
        Exit::new(EXIT_CONFIG, "config", "A file of the flags cannot be read, or it is not valid."),
    ];
    let var = |names: &[&str], meaning: &str| Var { used_by: "serve".to_string(), ..Var::reads(names, meaning) };
    let secrets = VarGroup {
        name: "The secret files".to_string(),
        vars: vec![
            var(&["PODRELAY_TLS_KEY_FILE"], "The file of the TLS key, when --key is not given."),
            var(&["PODRELAY_IROH_SECRET_FILE"], "The file of the iroh secrets, when --iroh-secret is not given."),
            var(
                &["PODRELAY_FORWARD_SECRET_FILE"],
                "The file of the secrets of the forward road, when --forward-secret is not given.",
            ),
            var(
                &["PODRELAY_DERP_KEYS_TOKEN_FILE"],
                "The file of the bearer of the DERP keys, when --derp-keys-token is not given.",
            ),
            var(
                &["PODRELAY_COVER_ISSUER_KEY_FILE"],
                "The file of the issuer key of the cover, when --cover-issuer-key is not given.",
            ),
            var(
                &["CREDENTIALS_DIRECTORY"],
                "The credentials of systemd. With no flag and no variable for a secret, podrelay reads the file of \
                 its name there: tls-key, iroh-secret, forward-secret, derp-keys-token or cover-issuer-key.",
            ),
        ],
    };
    let proxy = VarGroup {
        name: "The proxy of the targets and of the fetches".to_string(),
        vars: vec![
            var(
                &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"],
                "The proxy of the targets of the forward road and of the fetches of podrelay, the first that is \
                 set. The forward road takes http:// or socks5h:// alone. The loopback goes directly. A proxy that \
                 cannot be read stops the start.",
            ),
            var(&["no_proxy", "NO_PROXY"], "The targets and the hosts that go directly, not through the proxy."),
        ],
    };
    let variables = vec![secrets, proxy, pod_manual::pager::variables()];
    pod_manual::Facts { variables, exits, ..pod_manual::Facts::default() }
}

const DESCRIPTION: &[&str] = &[
    "podrelay is the daemon of a middleware of the relays of PodUtils. One process serves the DERP relay, the iroh relay and the ssh relay for each DNS name of the host.",
    "The TLS listener (port 443) has one certificate of the names. It sends each request to a road by its path.",
    "The DERP road has /derp and the probes of DERP. The iroh road has /relay and /ping. A GET or a HEAD of HTTP/1.1 to a probe of DERP, /generate_204 or /ping keeps its connection, as derper does. A probe that asks for the close ends it. /health gives the health of the host and its roads.",
    "The iroh road offers the versions 3, 2 and 1 of the relay protocol of iroh. A client of version 3 signs the URL that it dialed: https://NAME of each --name, with the port of --https when it is not 443.",
    "The forward road of the ssh relay has /connect/HOST/PORT and /v1/mint. --forward-secret turns it on. A token comes in the X-Relay-Token header, in ?token= or in the path /t/TOKEN/connect/HOST/PORT. A web page of each origin can use the road, as the token is the credential. A page can also read the answers of the mint and of /relays.json. The road dials public targets alone, port 25 never; --allow-private and --route add other targets.",
    "/v1/layer/HOST/PORT is the forward road in the resumable layer: a session outlives its link, and the target stays open while the client connects again. --resume-deadline sets how long a session with no link is kept, and --resume-budget sets the replay buffers of all sessions.",
    "A session of the ssh relay has no cap of bytes by default. --max-session-mib sets one for each road, the reverse road too: a session past it ends with the close code 1009. A session of the forward road ends after 12 hours, or after --session-hours. --idle, --keepalive and --connect move its other times. /relays.json gives the limits in force. max_session_bytes is the cap of the forward road and max_reverse_session_bytes is the cap of the reverse road; 9007199254740991 is no cap.",
    "The relay holds the bytes that an operator of the reverse road does not read in time. --reverse-queue-mib sets how many for one operator. A session past it ends with the close code 1011 (relay backpressure). /relays.json gives the value as reverse_queue_bytes, and a client of the resumable layer keeps three quarters of it in flight. All operators together hold half of --memory-ceiling. Past that, the session with the most bytes ends first. A session with 1 MiB or less goes on up to three quarters of the ceiling.",
    "The cleartext road is on the HTTPS port beside TLS, for a client whose proxy cuts TLS: a connection whose first byte begins no TLS handshake. It has /health, POST /v1/mint?once=1, which mints a token of one session, and /connect/HOST/PORT with such a token, which the upgrade spends. Each other request gets 403 there. --no-cleartext turns it off.",
    "The TLS listener offers HTTP/2 before HTTP/1.1. Each stream of HTTP/2 goes to the road of its path. An extended CONNECT of a WebSocket (RFC 8441) is the upgrade of its path. The documents and the mint answer on their stream. The HTTP road and the probes ask for HTTP/1.1 again, but POST /v1/http/one/ runs on its stream. --no-http2 offers HTTP/1.1 alone.",
    "--sshd ADDR:PORT names the sshd of the owner. A connection of the HTTPS port whose first four bytes are SSH- goes to it, each byte untouched. The sshd authenticates the client: podrelay asks for no token. A client of an sshd that does not answer gets one line that says so.",
    "With the ssh road alone, the HTTPS port shows a built-in static site at / and in each path of no road. The site has a plain Server header and no word that names a protocol. A client with a token still reaches the roads. --cover DIR shows the site of a tree in its place. --cover-server VALUE sets its Server header. --no-cover turns the cover off: GET / then gives the page of the roads. A DERP or iroh road, --sshd or no ssh road turns the default cover off too, and GET / gives the page of the roads. Under a cover, each document and probe gets the 404 page of the site. --control-socket PATH serves them on a Unix socket of mode 0600. With no socket, they stay off the public listener. A road of a token needs the credential of the cover in the X-Cover-Credential header. POST /v1/delegate with a token gives that credential, bound to the TLS connection. The mint takes a POST with a body alone. The cleartext road is the site too. --cover-script FILE reads the cover script, the measured record sizes and timing of the site.",
    "--proxy-protocol RANGES names the TCP balancers of the owner. A connection from one must begin with a PROXY header of version 1 or 2, which names the client. The caps, the brake and the lines then count that client. A connection from another peer that begins with a PROXY header is closed.",
    "The HTTP road carries a session of the forward road in plain requests, for a client whose proxy refuses the WebSocket upgrade. POST /v1/http/open/HOST/PORT opens a session with a token; the requests of /v1/http/s/ID carry its bytes with the key of the session. POST /v1/http/one/HOST/PORT carries the session in one request whose body goes in chunks. /v1/http/open-layer/ and /v1/http/one-layer/ carry a link of the resumable layer.",
    "--mint sets whom /v1/mint and /v1/pair serve: anyone, nobody, the keys of a list, or the members of a net. keys:FILE names a file in the format of a node's allowlist. keys:https://URL names a list that podrelay fetches each --list-ttl seconds. A copy older than --list-ttl and --list-stale lets no key in. A request with no key gets 401 with a challenge. The client signs the challenge with its key and sends it again. A key off the list gets 403. Each key has a share of the table of pairs.",
    "--mint net mints for the members of a net. Its owner signs the document of the net with podssh net. --net names its file, by default /var/lib/podrelay/net.doc. podrelay reads the file and checks the signature of the owner for each request. A member mints where the policy of the net lets it reach relay:*. net,keys:FILE also lets in the keys of a list. A host with no document that it can trust does not start.",
    "--deployment NAME=HOSTS adds a deployment to a list that the ssh road signs in /relays.json. The key of --list-key signs it, and podrelay makes the key when it is missing. A client that trusts the key adds the deployments of the list to its own list.",
    "The forward road dials its targets through the proxy of HTTPS_PROXY or ALL_PROXY, where one is set. The loopback and the targets of NO_PROXY go directly. A refusal of the proxy is a 502 with the status of the proxy.",
    "The fetches of podrelay go through the same proxy: ACME, the list of keys of a URL and the DERP keys. They trust the default roots. --ca-file sets a CA file in their place.",
    "The reverse road of the ssh relay comes on with the forward road. It has /v1/pair, /v1/node/NAME, /v1/connect/NAME, /v1/status/NAME and /v1/stop/NAME, with /v1/renew, /v1/rotate, /v1/halt and /v1/resume. For POST /v1/renew/NAME, send the node token or the stop token in the X-Relay-Token header or in ?token=. Use curl -X POST -H \"X-Relay-Token: $TOKEN\" \"$RELAY/v1/renew/$NAME\". The pair then ends 72 h later, and its tokens stay. A node that lost its link connects with /v1/node/NAME?replace=1. It then takes the place of its older socket at once, one time in 5 s. /v1/mailbox is the mailbox of the pairing by a code. The pairs are in memory, and a restart of podrelay ends them, unless --state names a directory. With --mint nobody, /v1/pair makes no pair, and /health says reverse: false. Another path of the ssh contract gets 501: this daemon does not serve it yet.",
    "--state DIR keeps the pairs in a directory of mode 0700. podrelay writes each change whole before it answers, and reads the directory at its start. A node then joins again with its old pair. One podrelay alone uses a directory: a second one does not start. A file of the pairs that podrelay cannot read stops the start. A bad file of one net is set aside with a warning, and the other nets go on.",
    "--nets lets this relay keep nets that it does not know before. The owner of a net signs a list of the keys of its machines, and gives it to /v1/net/OWNER/put. The members of the list read it, and make the pairs of their nodes. They draw legs to each other by key, also while the computer of the owner is off. A new list ends the legs and the pairs of each key that it does not name. --nets anyone takes the lists of each owner. --nets keys:FILE takes those of the owners whose keys are in the file, in the format of a node's allowlist. podrelay reads the file again for each list and each hour, and drops the lists of the other owners. A member signs a name of this relay, so give each of them with --name. A relay that is full refuses a new owner, and keeps each owner that is there. --nets-lists sets the most lists. --nets needs --state, and it turns the default cover off. /relays.json gives the limits of the nets, and /health counts them.",
    "Each name has /llms.txt and /llms-full.txt: the documents of the relay of the name, made from the facts of the relays and the roads that are on. Each name also has /relays.json in the shape of its relay: for the ssh relay, the host, the limits and the offer of the resumable layer; for the ts and iroh relays, the hosts in order. /derpmap.json at a name of the ts relay sends the client to the DERP map of the Worker. /trace gives the leg of a dial, with a token in the X-Relay-Token header. /v1/probe/drip and /v1/probe/anything show what a path does to a stream.",
    "The plain listener (port 80) answers /generate_204 and the challenges of Tailscale and iroh in it. It keeps that connection as the TLS listener does. It sends each other request to HTTPS. STUN (UDP 3478) and the QUIC address discovery of iroh (UDP 7842) answer each source at a bound rate.",
    "A connection past --max-connections is closed at its accept. A connection from an address that holds --max-connections-per-address connections is closed at its accept too. An IPv6 address counts by its /64, and the loopback has no cap of its own. Over --memory-ceiling, each new session is refused with the close code 1013, and /health says ok: false.",
    "At SIGTERM or SIGINT, podrelay stops its listeners, and each session of each road gets the close code 1012 (relay restarting). A WebSocket of the ssh relay gets it: the forward road, the resumable layer, the reverse road and the mailbox. A session of the HTTP road gets it in the 410 of its next request. The one-POST form gets it in the trailer X-Close of its last chunk. A DERP client gets the restart frame of DERP first: connect again after 1 s, and try for 5 s. An iroh client gets the close. A client connects again after it. podrelay waits 3 s at most for the clients to answer.",
    "podrelay mint writes one token of the scope forward or iroh, made from the first secret of the file of --secret. The file must be private: podrelay refuses a file that others can read. --life sets the life of the token in seconds. podrelay docs HOST writes the llms.txt of the relay of the host, or its llms-full.txt with --full, as the daemon serves them at that name.",
    "podrelay conform HOST... checks that each host keeps the contract of its relay. A name of the facts tells its relay, and a label of the name (ssh, ts or iroh) does too. Else give the relay before the name, as ts=NAME. Each check gives one row: pass, fail with the reason, or not seen with the reason. A contract that is newer than this build is no failure, and its row says so. The checks are the health of /health, /llms.txt, the contract version, the close codes and the routes of /llms-full.txt; the fields and limits of /relays.json; the mint, a token with a wrong MAC and a token of the other scope; the token that each host minted, on each host of its relay; the Split-HTTP transport of an ssh relay that offers it, with a session of some bytes where --target names a target; the renewal of a pair of an ssh relay, and the limits in the frames to its node and its operator; a DERP exchange between two keys; an exchange of iroh datagrams; STUN and QUIC address discovery of a middleware. Before the checks, podrelay admits its two DERP keys at the origin of the ts relay for 15 minutes (POST /v1/admit). A middleware can take 2 minutes to accept a key. --json writes the rows as one JSON object. The exit code is 0 when no check failed and each required check passed. podrelay connects to the hosts directly, not through a proxy.",
    "Each secret is in a file: the iroh secrets, the forward secrets, the bearer of the DERP keys and the TLS key. podrelay print-unit writes a unit of systemd that gives each file as a credential.",
];

fn s(t: &str) -> String {
    t.to_string()
}

/// The manual of the command tree `cmd`.
pub fn manual(cmd: clap::Command) -> Manual {
    let mut m = pod_manual::clap::read(cmd).with_help_flags();
    m.version = env!("CARGO_PKG_VERSION").to_string();
    let epoch = option_env!("SOURCE_DATE_EPOCH").and_then(|s| s.trim().parse().ok());
    m.date = epoch.map(pod_manual::model::date_of).unwrap_or_default();
    m.description = DESCRIPTION.iter().map(|p| s(p)).collect();
    m.facts = facts();
    let example = |command: &str, meaning: &str| Example { command: s(command), meaning: s(meaning) };
    m.examples = vec![
        example(
            "podrelay serve --name mw-1.ts.example --name mw-1.iroh.example --acme --derp-keys /etc/podrelay/derp-keys --iroh-secret /etc/podrelay/iroh-secret",
            "Serve DERP and iroh on two names, with a certificate from Let's Encrypt.",
        ),
        example(
            "podrelay print-unit --name mw-1.ts.example --acme --derp-open > /etc/systemd/system/podrelay.service",
            "Write the unit of systemd of a daemon.",
        ),
        example(
            "podrelay mint --scope forward --secret /etc/podrelay/forward-secret",
            "Write one token of the scope forward, with the first secret of the file.",
        ),
        example("podrelay docs --full mw-1.ts.example", "Write the whole document of the relay of a host."),
        example(
            "podrelay conform tcp.ssh.relay.example mw-1.ssh.relay.example",
            "Check that a token of each host opens a session on the other.",
        ),
        example("podrelay man --no-pager serve", "Write the section of podrelay serve, with no pager."),
    ];
    m.see_also = vec![s("https://github.com/PodUtils/podcrates")];
    if let Some(root) = m.commands.iter_mut().find(|c| c.path.is_empty()) {
        root.lead = vec![
            example("podrelay serve --name NAME --acme --derp-open", "Serve the relays."),
            example("podrelay man", "Read the manual."),
        ];
        let group =
            |title: &str, words: &[&str]| Group { title: s(title), commands: words.iter().map(|w| s(w)).collect() };
        root.groups = vec![
            group("Serve the relays", &["serve", "print-unit"]),
            group("Make a token and read the documents", &["mint", "docs"]),
            group("Check the relays", &["conform"]),
            group("Read the manual", &["man"]),
        ];
    }
    m
}

/// The documents of `llms.txt`. Their text is not in the binary.
#[cfg(test)]
pub fn docs() -> Vec<pod_manual::llms::Doc> {
    vec![pod_manual::llms::Doc {
        path: s("README.md"),
        meaning: s("The daemon of a middleware: its roads, its budget and the command line of podrelay."),
        body: String::new(),
    }]
}

/// The base of the links of `llms.txt`.
#[cfg(test)]
pub const DOCS_BASE: &str = "https://github.com/PodUtils/podcrates/blob/main/crates/pod-relay-serve/";
