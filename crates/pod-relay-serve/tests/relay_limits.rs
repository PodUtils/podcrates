//! `docs/relay-limits.md` against the constants of the code: each row with
//! an `Id` has the value that the constants give, no row is missing and none
//! is too many; and each Close that the page names is a row of the
//! contract's tables, the planned stop's or the memory ceiling's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pod_core::Class;
use pod_relay::reverse::layered::NODE_BUDGET;
use pod_relay_core::contract::ssh::reverse as contract;
use pod_relay_core::contract::ssh::{FORWARD_CLOSES, LIMITS, NO_BYTE_CAP, REVERSE_CLOSES, UNPUBLISHED_SESSION_BYTES};
use pod_relay_core::ssh::{brake, http_road, layer, mailbox, owner, pairs, slots, stop};
use pod_relay_serve::budget;
use pod_relay_serve::ssh::reverse::queues;
use pod_relay_serve::ssh::{TOKEN_LIFE_MS, reverse};
use pod_session::{pump, replay, resume};

/// The machines of the two teams of the page's load.
const TEAMS: [u64; 2] = [29, 20];

fn page() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/relay-limits.md");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace("\r\n", "\n")
}

/// A count of bytes, in the largest unit that holds it whole.
fn bytes(n: u64) -> String {
    if n >= 1 << 20 && n.is_multiple_of(1 << 20) {
        return format!("{} MiB", n >> 20);
    }
    if n >= 1 << 10 && n.is_multiple_of(1 << 10) {
        return format!("{} KiB", n >> 10);
    }
    format!("{n} bytes")
}

/// A cap of bytes: `no cap`, or its bytes.
fn cap(n: u64) -> String {
    if n >= NO_BYTE_CAP { "no cap".to_string() } else { bytes(n) }
}

/// A time in ms: in hours when it is whole hours, else in seconds.
fn time(ms: u64) -> String {
    assert!(ms.is_multiple_of(1000), "{ms} ms is no whole second");
    let s = ms / 1000;
    if s >= 3600 && s.is_multiple_of(3600) { format!("{} h", s / 3600) } else { format!("{s} s") }
}

/// The connections of `n` machines behind one address where each two hold one
/// stream: a node socket of each, and a leg of each two.
fn mesh(n: u64) -> u64 {
    n + n * (n - 1) / 2
}

/// The moves for bytes of a copy of 1 GiB at a relay that publishes no cap.
fn moves_of_a_gib_with_no_cap() -> u64 {
    let at = pod_relay::relay::reverse_move_bytes(Some(NO_BYTE_CAP));
    (1_u64 << 30).checked_div(at).unwrap_or(0)
}

/// Each limit of the page by its id, from the constants.
fn limits() -> BTreeMap<&'static str, String> {
    let ms = |d: std::time::Duration| d.as_millis() as u64;
    let address = slots::PER_ADDRESS as u64;
    let machines: u64 = TEAMS.iter().sum();
    // The default relay's contract states its optional cap of messages.
    let spec = include_str!("../../pod-relay/tests/spec/relay-spec-2026-10-03-r2.txt");
    let messages = if spec.contains("REVERSE_MAX_MESSAGES_PER_MINUTE=0") { "off" } else { "not off" };
    // The queue of one operator that a daemon with its default flags publishes.
    let queue = queues::Queues::default().one() as u64;
    let queues_most = queues::most(budget::MEMORY);
    let mesh_most = (1..=address).take_while(|n| mesh(*n) <= address).last().unwrap_or(0);
    BTreeMap::from([
        ("forward-bytes", cap(LIMITS.max_session_bytes)),
        ("reverse-bytes", cap(LIMITS.max_reverse_session_bytes)),
        ("forward-age", time(LIMITS.max_session_ms)),
        ("forward-idle", time(LIMITS.idle_timeout_ms)),
        ("forward-connect", time(LIMITS.connect_timeout_ms)),
        ("forward-frame", bytes(LIMITS.max_frame_bytes)),
        ("reverse-frame", bytes(contract::OPERATOR_PAYLOAD_MAX as u64)),
        ("reverse-queue", bytes(queue)),
        ("reverse-queue-least", bytes(reverse::outbox::BOUND as u64)),
        ("reverse-queue-node", bytes(reverse::outbox::BOUND as u64)),
        ("reverse-text-node", bytes(reverse::outbox::TEXT_MOST as u64)),
        ("reverse-open", time(ms(reverse::OPEN_WAIT))),
        ("reverse-messages", messages.to_string()),
        ("pair-life", time(pairs::LIFETIME_MS)),
        ("label-pairs", pairs::PER_LABEL.to_string()),
        ("owner-pairs", pairs::PER_OWNER.to_string()),
        ("owner-token", time(owner::LIFE_MS)),
        ("owner-token-most", time(owner::LIFE_MOST_MS)),
        ("node-replace", time(contract::REPLACE_EVERY_MS)),
        ("token-life", time(TOKEN_LIFE_MS)),
        ("node-sessions", reverse::MAX_SESSIONS.to_string()),
        ("node-streams", (NODE_BUDGET / replay::DEFAULT_CAPACITY).to_string()),
        ("address-connections", address.to_string()),
        ("address-requests", brake::PER_MINUTE.to_string()),
        ("address-window", time(brake::WINDOW_MS)),
        ("relay-connections", budget::CONNECTIONS.to_string()),
        ("relay-memory", bytes(budget::MEMORY)),
        ("relay-queues", bytes(queues::shared(budget::MEMORY))),
        ("relay-queues-most", bytes(queues_most)),
        ("relay-pairs", pairs::MAX_PAIRS.to_string()),
        ("mailbox-message", bytes(mailbox::MESSAGE_MOST as u64)),
        ("mailbox-stored", bytes(mailbox::STORED as u64)),
        ("relay-forward-streams", (layer::BUDGET / replay::DEFAULT_CAPACITY).to_string()),
        ("relay-http-sessions", http_road::MOST.to_string()),
        ("relay-stop", time(stop::WAIT_MS)),
        ("unpublished-bytes", bytes(UNPUBLISHED_SESSION_BYTES)),
        ("layer-move-bytes", bytes(resume::MOVE_BYTES)),
        ("layer-move-age", time(ms(resume::MOVE_AGE))),
        ("layer-window", bytes(replay::PAIR_WINDOW as u64)),
        ("layer-window-published", bytes(replay::pair_window(Some(queue)) as u64)),
        ("layer-window-most", bytes(replay::PAIR_WINDOW_MAX as u64)),
        ("layer-dead", time(ms(pump::DEAD_AFTER))),
        ("layer-wait", time(ms(resume::RESUME_DEADLINE))),
        ("load-node-sockets", machines.to_string()),
        ("load-legs-left", (address - machines).to_string()),
        ("load-pairs", machines.to_string()),
        // A relay that mints for keys takes the challenge and the proof.
        ("load-pairs-keys", (2 * machines).to_string()),
        ("load-pairs-mints-keys", (4 * machines).to_string()),
        ("load-mesh-20", mesh(TEAMS[1]).to_string()),
        ("load-mesh-29", mesh(TEAMS[0]).to_string()),
        ("load-mesh-most", mesh_most.to_string()),
        ("load-mesh-left", (address - mesh(mesh_most)).to_string()),
        ("load-moves", ((1_u64 << 30) / resume::MOVE_BYTES).to_string()),
        ("load-moves-no-cap", moves_of_a_gib_with_no_cap().to_string()),
        ("load-queues", bytes((address * queue).min(queues_most))),
    ])
}

/// Each row of `page` whose first cell is an id in a code span: the id and
/// its third cell, the value.
fn rows(page: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for line in page.lines().filter(|line| line.starts_with("| `")) {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        rows.push((cells[0].trim_matches('`').to_string(), cells[2].to_string()));
    }
    rows
}

/// What differs between `page` and the constants, one line for each.
fn faults(page: &str) -> Vec<String> {
    let (want, mut seen, mut faults) = (limits(), BTreeMap::new(), Vec::new());
    for (id, value) in rows(page) {
        match want.get(id.as_str()) {
            None => faults.push(format!("{id}: no constant gives it")),
            Some(want) if *want != value => faults.push(format!("{id}: the page has {value:?}, the code {want:?}")),
            Some(_) => {}
        }
        if seen.insert(id.clone(), value).is_some() {
            faults.push(format!("{id}: two rows"));
        }
    }
    let missing = want.keys().filter(|id| !seen.contains_key(**id));
    faults.extend(missing.map(|id| format!("{id}: no row of the page")));
    faults
}

#[test]
fn each_limit_of_the_page_is_the_constant_of_the_code() {
    let faults = faults(&page());
    assert!(faults.is_empty(), "docs/relay-limits.md: {faults:#?}");
}

/// The check itself: a changed value, a row that goes and a new row are
/// each found.
#[test]
fn a_page_that_differs_is_found() {
    let page = page();
    let row = page.lines().find(|line| line.starts_with("| `unpublished-bytes` |")).expect("the row");
    let changed = page.replace(row, &row.replace("64 MiB", "65 MiB"));
    assert_eq!(faults(&changed), [r#"unpublished-bytes: the page has "65 MiB", the code "64 MiB""#]);
    assert_eq!(faults(&page.replace(row, "")), ["unpublished-bytes: no row of the page"]);
    let more = format!("{page}\n| `new-limit` | a limit | 1 | |\n");
    assert_eq!(faults(&more), ["new-limit: no constant gives it"]);
}

/// The two crates that hold a limit twice agree, so that the page has one
/// value of each.
#[test]
fn the_daemon_keeps_the_values_of_the_contract() {
    assert_eq!(reverse::outbox::BOUND as u64, contract::BACKPRESSURE_BYTES);
    assert_eq!(reverse::link::REPLACE_EVERY.as_millis() as u64, contract::REPLACE_EVERY_MS);
    assert_eq!(replay::pair_window(Some(contract::BACKPRESSURE_BYTES)), replay::PAIR_WINDOW);
    assert_eq!(reverse::OPEN_WAIT.as_secs(), contract::OPEN_TIMEOUT_S);
    assert_eq!(pod_relay::relay::three_quarters(UNPUBLISHED_SESSION_BYTES), resume::MOVE_BYTES);
}

/// Each code span that is a code of a Close and its reason (`1009 session
/// byte cap`) is a Close that a relay sends.
#[test]
fn each_close_of_the_page_is_a_close_of_the_relay() {
    let page = page();
    let of_a_close = |span: &&str| span.len() > 5 && span.starts_with("10") && span.as_bytes()[4] == b' ';
    // The odd parts between backticks are the code spans; the page has no
    // fenced block.
    let named: Vec<&str> = page.split('`').skip(1).step_by(2).filter(of_a_close).collect();
    assert!(named.len() > 10, "the closes of the page: {named:?}");
    let mut known: Vec<String> =
        FORWARD_CLOSES.iter().chain(REVERSE_CLOSES).map(|c| format!("{} {}", c.code, c.reason)).collect();
    known.push(format!("1011 {}", contract::NODE_SESSION_CAP));
    known.push(format!("{} {}", stop::CODE, stop::REASON));
    known.push(format!("{} {}", budget::OVER_CODE, budget::OVER_REASON));
    for close in named {
        assert!(known.iter().any(|k| k == close), "{close:?} is no Close of the relay");
    }
}

/// The exit codes that the page names are those of the classes that it
/// means: a refusal, a relay that asks for a wait, and a lost relay.
#[test]
fn the_exit_codes_of_the_page_are_those_of_the_classes() {
    let page = page();
    let codes = [Class::Refused, Class::TempFail, Class::Unavailable].map(|class| class.exit_code());
    let named = page.match_indices("exit code ").filter_map(|(at, words)| {
        let digits: String = page[at + words.len()..].chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u8>().ok()
    });
    let named: BTreeSet<u8> = named.collect();
    assert_eq!(named, BTreeSet::from(codes), "the exit codes of docs/relay-limits.md");
}
