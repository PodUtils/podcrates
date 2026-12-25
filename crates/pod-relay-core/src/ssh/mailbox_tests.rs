//! The role's mailbox table, command by command, as
//! magic-wormhole-mailbox-server's `server_websocket.py` answers them: the
//! bind of podssh's AppID alone, a nameplate allocated and claimed, the
//! messages of a mailbox to each of its sides, a third side refused, and a
//! nameplate and a mailbox gone once each side let them go.

use std::collections::VecDeque;

use serde_json::{Value, json};

use super::*;

/// The time of the tests, in ms since the epoch.
const NOW: u64 = 1_700_000_000_000;

/// What one client hears outside its answers: a writer of [`OUTBOX`].
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<VecDeque<String>>>);

impl Heard {
    fn outbox(&self) -> Outbox {
        let queue = self.0.clone();
        Arc::new(move |text: String| {
            let mut queue = queue.lock().unwrap();
            let room = queue.len() < OUTBOX;
            if room {
                queue.push_back(text);
            }
            room
        })
    }
}

/// A table whose ids are drawn from a count.
fn table() -> Table {
    let count = Arc::new(AtomicU64::new(0));
    Table::new(Arc::new(move |out: &mut [u8]| {
        let n = count.fetch_add(1, Ordering::SeqCst).to_be_bytes();
        out.iter_mut().zip(n.iter().cycle()).for_each(|(o, b)| *o = *b ^ 0x5a);
        Ok(())
    }))
}

/// A client of `table`, bound as `side`, and what it hears outside its
/// answers.
fn client(table: &Table, side: &str) -> (Conn, Heard) {
    let heard = Heard::default();
    let mut conn = table.connection(heard.outbox());
    let answers = table.handle(&mut conn, &json!({ "type": "bind", "appid": APPID, "side": side, "id": "0001" }), NOW);
    assert_eq!(answers, vec![json!({ "type": "ack", "id": "0001" })], "a bind has its ack alone");
    (conn, heard)
}

/// The answer after the ack of `command`.
fn answer(table: &Table, conn: &mut Conn, command: Value) -> Value {
    let answers = table.handle(conn, &command, NOW);
    assert_eq!(answers[0]["type"], "ack", "{answers:?}");
    answers.get(1).cloned().unwrap_or(Value::Null)
}

fn heard(from: &mut Heard) -> Vec<Value> {
    let all: Vec<String> = from.0.lock().unwrap().drain(..).collect();
    all.iter().map(|text| serde_json::from_str(text).unwrap()).collect()
}

#[test]
fn another_appid_and_each_command_before_a_bind_are_refused() {
    let table = table();
    let mut conn = table.connection(Heard::default().outbox());
    let refused = answer(&table, &mut conn, json!({ "type": "allocate" }));
    assert_eq!((refused["type"].as_str(), refused["error"].as_str()), (Some("error"), Some("must bind first")));
    assert_eq!(refused["orig"]["type"], "allocate");
    let other = json!({ "type": "bind", "appid": "lothar.com/wormhole/text-or-file-xfer", "side": "abc" });
    assert!(answer(&table, &mut conn, other)["error"].as_str().unwrap().contains("alone"));
    let bad_side = json!({ "type": "bind", "appid": APPID, "side": "a b" });
    assert!(answer(&table, &mut conn, bad_side)["error"].as_str().unwrap().contains("letters and digits"));
    assert_eq!(answer(&table, &mut conn, json!({ "type": "ping", "ping": 7 })), json!({ "type": "pong", "pong": 7 }));
    assert_eq!(answer(&table, &mut conn, json!({ "type": "nope" }))["error"], "must bind first");
}

#[test]
fn two_sides_meet_at_a_nameplate_and_each_hears_each_message() {
    let table = table();
    let (mut giver, mut giver_heard) = client(&table, "aaaa");
    let allocated = answer(&table, &mut giver, json!({ "type": "allocate" }));
    let nameplate = allocated["nameplate"].as_str().unwrap().to_string();
    assert_eq!(nameplate, "1", "the shortest free nameplate");
    let listed = answer(&table, &mut giver, json!({ "type": "list" }));
    assert_eq!(listed["nameplates"], json!([{ "id": "1" }]));
    let id = answer(&table, &mut giver, json!({ "type": "claim", "nameplate": nameplate }))["mailbox"].clone();
    let id = id.as_str().unwrap().to_string();
    assert_eq!(id.len(), 32, "16 random bytes");
    let answers = table.handle(&mut giver, &json!({ "type": "open", "mailbox": id }), NOW);
    assert_eq!(answers.len(), 1, "an empty mailbox: the ack alone");
    table.handle(&mut giver, &json!({ "type": "add", "phase": "pake", "body": "53ab", "id": "0005" }), NOW);
    let echo = heard(&mut giver_heard);
    assert_eq!((echo.len(), echo[0]["side"].as_str(), echo[0]["phase"].as_str()), (1, Some("aaaa"), Some("pake")));

    let (mut taker, mut taker_heard) = client(&table, "bbbb");
    let claimed = answer(&table, &mut taker, json!({ "type": "claim", "nameplate": nameplate }));
    assert_eq!(claimed["mailbox"].as_str(), Some(id.as_str()));
    let answers = table.handle(&mut taker, &json!({ "type": "open", "mailbox": id }), NOW);
    assert_eq!(answers.len(), 2, "the ack, then the message kept");
    assert_eq!((answers[1]["type"].as_str(), answers[1]["body"].as_str()), (Some("message"), Some("53ab")));
    assert_eq!(answers[1]["id"], "0005");
    table.handle(&mut taker, &json!({ "type": "add", "phase": "pake", "body": "53cd" }), NOW);
    assert_eq!(heard(&mut giver_heard)[0]["body"], "53cd");
    assert_eq!(heard(&mut taker_heard)[0]["side"], "bbbb", "the sender hears its own");

    for conn in [&mut giver, &mut taker] {
        assert_eq!(answer(&table, conn, json!({ "type": "release" }))["type"], "released");
    }
    assert_eq!(answer(&table, &mut giver, json!({ "type": "list" }))["nameplates"], json!([]));
    for conn in [&mut giver, &mut taker] {
        assert_eq!(answer(&table, conn, json!({ "type": "close", "mood": "happy" }))["type"], "closed");
    }
    let (mut late, _) = client(&table, "cccc");
    let gone = answer(&table, &mut late, json!({ "type": "open", "mailbox": id }));
    assert_eq!(gone["error"], "no such mailbox", "a mailbox that each side closed is gone");
}

#[test]
fn a_third_side_of_a_code_is_refused_while_two_hold_it() {
    let table = table();
    let (mut one, _a) = client(&table, "aaaa");
    let nameplate = answer(&table, &mut one, json!({ "type": "allocate" }))["nameplate"].clone();
    let (mut two, _b) = client(&table, "bbbb");
    let id = answer(&table, &mut two, json!({ "type": "claim", "nameplate": nameplate }))["mailbox"].clone();
    assert!(id.is_string());
    let (mut three, _c) = client(&table, "cccc");
    let crowded = answer(&table, &mut three, json!({ "type": "claim", "nameplate": nameplate }));
    assert_eq!(crowded["error"], "crowded");
    let (mut four, _d) = client(&table, "dddd");
    assert_eq!(answer(&table, &mut four, json!({ "type": "open", "mailbox": id }))["error"], "crowded");
}

#[test]
fn a_side_that_released_a_nameplate_cannot_claim_it_again() {
    let table = table();
    let (mut one, _a) = client(&table, "aaaa");
    let nameplate = answer(&table, &mut one, json!({ "type": "allocate" }))["nameplate"].clone();
    let (mut two, _b) = client(&table, "bbbb");
    answer(&table, &mut two, json!({ "type": "claim", "nameplate": nameplate }));
    answer(&table, &mut one, json!({ "type": "release", "nameplate": nameplate }));
    let (mut again, _c) = client(&table, "aaaa");
    assert_eq!(answer(&table, &mut again, json!({ "type": "claim", "nameplate": nameplate }))["error"], "reclaimed");
}

#[test]
fn each_command_once_and_each_body_bounded() {
    let table = table();
    let (mut conn, _heard) = client(&table, "aaaa");
    answer(&table, &mut conn, json!({ "type": "allocate" }));
    assert!(answer(&table, &mut conn, json!({ "type": "allocate" }))["error"].as_str().unwrap().contains("greedy"));
    let early = answer(&table, &mut conn, json!({ "type": "add", "phase": "0", "body": "00" }));
    assert!(early["error"].as_str().unwrap().contains("must open"), "{early}");
    let id = answer(&table, &mut conn, json!({ "type": "claim", "nameplate": "1" }))["mailbox"].clone();
    table.handle(&mut conn, &json!({ "type": "open", "mailbox": id }), NOW);
    let long = "00".repeat(BODY_MOST);
    for body in ["0", "zz", long.as_str()] {
        let refused = answer(&table, &mut conn, json!({ "type": "add", "phase": "0", "body": body }));
        assert!(refused["error"].as_str().unwrap().contains("a body is hex"), "{refused}");
    }
    for n in 0..MESSAGES {
        let added = table.handle(&mut conn, &json!({ "type": "add", "phase": n.to_string(), "body": "00" }), NOW);
        assert_eq!(added.len(), 1, "message {n}: the ack alone");
    }
    let full = answer(&table, &mut conn, json!({ "type": "add", "phase": "x", "body": "00" }));
    assert!(full["error"].as_str().unwrap().contains("messages at most"), "{full}");
    let again = answer(&table, &mut conn, json!({ "type": "claim", "nameplate": "2" }));
    assert_eq!(again["error"], "only one claim per connection");
}

/// A nameplate and its mailbox go at the end of their life, by the
/// caller's clock; a listener whose writer is full hears no more.
#[test]
fn a_code_ends_with_its_life_and_a_full_writer_hears_no_more() {
    let table = table();
    let (mut one, mut one_heard) = client(&table, "aaaa");
    let id = answer(&table, &mut one, json!({ "type": "claim", "nameplate": "5" }))["mailbox"].clone();
    table.handle(&mut one, &json!({ "type": "open", "mailbox": id }), NOW);
    let full = Arc::new(|_: String| false);
    let mut deaf = table.connection(full);
    table.handle(&mut deaf, &json!({ "type": "bind", "appid": APPID, "side": "bbbb" }), NOW);
    table.handle(&mut deaf, &json!({ "type": "open", "mailbox": id }), NOW);
    table.handle(&mut deaf, &json!({ "type": "add", "phase": "0", "body": "00" }), NOW);
    table.handle(&mut one, &json!({ "type": "add", "phase": "1", "body": "01" }), NOW + 1);
    let said = heard(&mut one_heard);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[1]["server_tx"], json!((NOW + 1) as f64 / 1000.0));
    let later = NOW + LIFE_MS;
    let (mut late, _) = client(&table, "cccc");
    let listed = table.handle(&mut late, &json!({ "type": "list" }), later);
    assert_eq!(listed[1]["nameplates"], json!([]), "past its life");
    let gone = table.handle(&mut late, &json!({ "type": "open", "mailbox": id }), later);
    assert_eq!(gone[1]["error"], "no such mailbox");
}

/// What a client sends back to itself is short, so that answers that it
/// leaves unread hold little.
#[test]
fn an_id_a_ping_and_a_refused_command_that_go_back_are_short() {
    let table = table();
    let (mut conn, _heard) = client(&table, "aaaa");
    let long = "x".repeat(ECHO_MOST);
    for command in [
        json!({ "type": "ping", "ping": 1, "id": long }),
        json!({ "type": "ping", "ping": long }),
        json!({ "type": "nope", "more": long }),
    ] {
        let answers = table.handle(&mut conn, &command, NOW);
        assert_eq!(answers.last().unwrap()["type"], "error", "{answers:?}");
        assert!(answers.iter().all(|a| a.to_string().len() < ECHO_MOST), "{answers:?}");
    }
    let fits = "x".repeat(ECHO_MOST - 2);
    assert_eq!(answer(&table, &mut conn, json!({ "type": "ping", "ping": fits }))["pong"], fits.as_str());
}

/// The messages of all mailboxes have one bound, and a mailbox that goes gives
/// its room back.
#[test]
fn the_messages_of_all_mailboxes_have_one_bound() {
    let table = table();
    let body = "00".repeat(BODY_MOST / 2);
    let add = json!({ "type": "add", "phase": "0", "body": body });
    let opened = |n: usize| {
        let mut conn = table.connection(Arc::new(|_| true));
        table.handle(&mut conn, &json!({ "type": "bind", "appid": APPID, "side": "aaaa" }), NOW);
        let id = answer(&table, &mut conn, json!({ "type": "claim", "nameplate": n.to_string() }))["mailbox"].clone();
        table.handle(&mut conn, &json!({ "type": "open", "mailbox": id }), NOW);
        conn
    };
    let (mut conns, mut stored) = (vec![opened(1)], 0);
    let refused = loop {
        if stored % MESSAGES == 0 && stored > 0 {
            conns.push(opened(conns.len() + 1));
        }
        let answers = table.handle(conns.last_mut().unwrap(), &add, NOW);
        if let Some(refused) = answers.get(1) {
            break refused.clone();
        }
        stored += 1;
        assert!(stored * BODY_MOST <= STORED, "{stored} messages, and no bound");
    };
    assert!(refused["error"].as_str().unwrap().contains("as much as they take"), "{refused}");
    assert!(stored * BODY_MOST > STORED / 2, "only {stored} messages");
    assert_eq!(answer(&table, &mut conns[0], json!({ "type": "close" }))["type"], "closed");
    let mut next = opened(conns.len() + 1);
    assert_eq!(table.handle(&mut next, &add, NOW).len(), 1, "the room of the closed one");
}
