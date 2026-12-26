//! The window of an upload on the forward road of a relay (`?taken=frame`,
//! `docs/wire.md`, section 2). A WebSocket cannot tell a sender to wait, so
//! a relay that must read each frame ends an upload to a slow target with
//! `1013 target write backlog`. With this option the relay counts the bytes
//! whose write to the target ended, and the client keeps the bytes that are
//! not counted at the window of the relay or less.
//!
//! The client asks by itself on a path of `/connect/` ([`ask`]). A relay that
//! knows the option says its window in the header [`HEADER`] of its `101`,
//! and in the hello that is its first frame. Any other relay says neither,
//! and the session then does as a session with no option.
//!
//! What the count does not say: the relay counts a byte when its connection
//! to the target took it. The program of the target can still lose it.
//!
//! A count that falls, that passes what was sent, or that is no number is a
//! fault of the relay. The session ends with a Close `1002`: a wrong count
//! can hold the upload for ever, or say that the target has bytes that it
//! has not.

use std::borrow::Cow;
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;
use tokio::sync::Notify;

use crate::frame;
use crate::handshake::is_lease;

/// The header of a `101` that says the window of the relay, in bytes.
pub const HEADER: &str = "X-Relay-Taken";

/// The header of a `101` that says the byte cap of the session, both ways
/// together (`docs/wire.md`, section 2): the contract's, as each road's upgrade
/// reads both headers in one place.
pub const SESSION_HEADER: &str = "X-Relay-Session-Bytes";

/// The least window that a client keeps. The relay can leave less than 64 KiB
/// uncounted, so a smaller window could stand still for ever: a client of
/// such a relay sends with no window.
pub const LEAST_WINDOW: u64 = 128 * 1024;

/// The bytes that a session reads ahead of its caller while an upload waits
/// for its window: the counts come behind the bytes of the target. When they
/// are full too, the upload goes on with no window. The memory is taken only
/// in such a wait.
pub const READ_AHEAD: usize = 4 << 20;

/// The path of the forward road.
const ROAD: &str = "/connect/";
/// The largest text frame that is read as one of the relay.
const TEXT_MAX: usize = 1024;

/// What an upgrade asked of the option, and what its answer said.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offer {
    asked: bool,
    /// The caller asked for `?end=frame` itself: it reads the hello.
    texts: bool,
    window: Option<u64>,
    /// What [`SESSION_HEADER`] said, asked or not.
    session: Option<u64>,
}

impl Offer {
    /// With the value of [`SESSION_HEADER`] in the answer, if it came: a whole
    /// number over 0 in decimal digits. Any other text is as no header.
    pub fn capped(mut self, header: Option<&str>) -> Offer {
        let digits = |v: &&str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
        self.session = header.map(str::trim).filter(digits).and_then(|v| v.parse().ok()).filter(|n| *n > 0);
        self
    }

    /// What [`Offer::capped`] read.
    pub fn session_bytes(&self) -> Option<u64> {
        self.session
    }

    /// With the value of [`HEADER`] in the answer, if it came.
    pub fn answered(mut self, header: Option<&str>) -> Offer {
        self.window = header.and_then(|v| v.trim().parse().ok()).filter(|n| self.asked && *n >= LEAST_WINDOW);
        self
    }
}

/// `path` with the option, where it is a path of the forward road, and what
/// was asked. A lease signs its whole path, so an upgrade with one keeps the
/// path as it is.
pub fn ask<'a>(path: &'a str, credential: &str) -> (Cow<'a, str>, Offer) {
    let (road, query) = path.split_once('?').unwrap_or((path, ""));
    let has = |pair: &str| query.split('&').any(|p| p == pair);
    let offer = |asked| Offer { asked, texts: has("end=frame"), ..Offer::default() };
    if query.split('&').any(|p| p.starts_with("taken=")) {
        return (Cow::Borrowed(path), offer(has("taken=frame")));
    }
    if !road.starts_with(ROAD) || is_lease(credential) {
        return (Cow::Borrowed(path), Offer::default());
    }
    let joint = if query.is_empty() { '?' } else { '&' };
    (Cow::Owned(format!("{}{joint}taken=frame", path.trim_end_matches('?'))), offer(true))
}

/// The window of one session that asked.
pub(crate) struct Window {
    state: Mutex<State>,
    /// Woken when a sender that waits must look again.
    pub(crate) room: Notify,
    /// One message at a time: a sender that waits keeps its place.
    pub(crate) turn: tokio::sync::Mutex<()>,
}

struct State {
    /// The caller reads the texts that are not of the count: it asked for
    /// `?end=frame`, and no hello said that the relay does not take it.
    texts: bool,
    /// The relay counts.
    on: bool,
    /// No frame of the relay came: the next one can be the hello.
    first: bool,
    window: Option<u64>,
    sent: u64,
    taken: u64,
    /// The relay sends no more counts.
    ended: bool,
}

/// What a sender may do with a message.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Room {
    /// Send this many bytes of it.
    For(usize),
    /// Wait.
    Full,
    /// No count comes any more, and there is no room.
    Ended,
}

/// What a frame of the relay is.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// The caller's.
    Data,
    /// The option's own.
    Own,
    /// A fault of the relay.
    Fault(String),
}

impl Window {
    /// The window of a session that asked with `offer`; none for one that
    /// did not.
    pub(crate) fn of(offer: Offer) -> Option<Box<Window>> {
        let (on, window) = (offer.window.is_some(), offer.window);
        let state = State { texts: offer.texts, on, first: true, window, sent: 0, taken: 0, ended: false };
        offer.asked.then(|| {
            Box::new(Window { state: Mutex::new(state), room: Notify::new(), turn: tokio::sync::Mutex::new(()) })
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The bytes that the relay counted, once it said that it counts.
    pub(crate) fn taken(&self) -> Option<u64> {
        let state = self.state();
        state.on.then_some(state.taken)
    }

    /// `n` bytes of payload go out now.
    pub(crate) fn sends(&self, n: usize) {
        self.state().sent += n as u64;
    }

    /// `n` bytes that [`Window::sends`] counted did not go.
    pub(crate) fn took_back(&self, n: usize) {
        self.state().sent -= n as u64;
    }

    /// How much of a message of `want` bytes may go. A message larger than
    /// half the window goes in parts, so that the rest that the relay leaves
    /// uncounted never holds one back for ever.
    pub(crate) fn room_for(&self, want: usize) -> Room {
        let state = self.state();
        let Some(window) = state.window else { return Room::For(want) };
        let part = want.min(usize::try_from(window / 2).unwrap_or(usize::MAX));
        if state.sent - state.taken + part as u64 <= window {
            Room::For(part)
        } else if state.ended {
            Room::Ended
        } else {
            Room::Full
        }
    }

    /// The relay sends nothing more: each sender that waits ends.
    pub(crate) fn end(&self) {
        self.state().ended = true;
        self.room.notify_waiters();
    }

    /// Read a whole message of the relay that is no Close.
    pub(crate) fn hears(&self, opcode: u8, payload: &[u8]) -> Heard {
        let mut state = self.state();
        let first = std::mem::replace(&mut state.first, false);
        if opcode != frame::OPCODE_TEXT || !(first || state.on) {
            return Heard::Data;
        }
        let said: Value = match payload.len() {
            0..=TEXT_MAX => serde_json::from_slice(payload).unwrap_or_default(),
            _ => Value::Null,
        };
        match said["type"].as_str() {
            Some("taken") if state.on => {
                let Some(taken) = said["bytes"].as_u64() else {
                    return Heard::Fault("the relay sent a count of taken bytes that is no number".into());
                };
                if taken < state.taken || taken > state.sent {
                    let (before, sent) = (state.taken, state.sent);
                    return Heard::Fault(format!(
                        "the relay counts {taken} bytes taken, after {before}, of {sent} sent"
                    ));
                }
                state.taken = taken;
                self.room.notify_waiters();
                return Heard::Own;
            }
            Some("hello") if first && said["taken"] == "frame" => {
                state.on = true;
                state.window = said["window"].as_u64().filter(|n| *n >= LEAST_WINDOW).or(state.window);
                // A relay can count and not take the end frame. Its hello then
                // says so, and the caller gets no hello, as from a relay that
                // does not know the end frame.
                state.texts &= said["end"] == "frame";
            }
            _ => {}
        }
        // A text of a type that is not known is no fault. The caller that
        // asked for texts of its own reads each one but the counts.
        if state.on && !state.texts { Heard::Own } else { Heard::Data }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    impl Window {
        fn heard(&self, frame: &Frame) -> Heard {
            self.hears(frame.opcode, &frame.payload)
        }
    }

    /// The window of the default relay.
    const WORKER: u64 = 3 << 20;

    fn text(said: &str) -> Frame {
        Frame { fin: true, opcode: frame::OPCODE_TEXT, payload: said.as_bytes().to_vec() }
    }

    fn asked(path: &str, header: Option<&str>) -> Box<Window> {
        Window::of(ask(path, "tok").1.answered(header)).expect("a path of the road")
    }

    #[test]
    fn the_client_asks_on_the_forward_road_alone_and_never_with_a_lease() {
        for (path, credential, wire, asks) in [
            ("/connect/h/22", "tok", "/connect/h/22?taken=frame", true),
            ("/connect/h/22?end=frame", "tok", "/connect/h/22?end=frame&taken=frame", true),
            ("/connect/h/22?taken=frame", "tok", "/connect/h/22?taken=frame", true),
            ("/connect/h/22?taken=no", "tok", "/connect/h/22?taken=no", false),
            ("/connect/h/22", "lease1.abc", "/connect/h/22", false),
            ("/v1/connect/name", "tok", "/v1/connect/name", false),
            ("/v1/layer/h/22", "tok", "/v1/layer/h/22", false),
        ] {
            let (got, offer) = ask(path, credential);
            assert_eq!((got.as_ref(), Window::of(offer).is_some()), (wire, asks), "{path} {credential}");
        }
    }

    /// The vectors that the relays hold too: each hello and each count, read
    /// as this client reads it.
    #[test]
    fn each_vector_of_a_text_is_read_as_it_says() {
        let doc: Value = serde_json::from_str(include_str!("../../pod-relay-core/vectors/taken.json")).unwrap();
        let mut read = 0;
        for v in doc["vectors"].as_array().unwrap().iter().filter(|v| v["kind"] == "count") {
            let name = v["name"].as_str().unwrap();
            let window = asked("/connect/h/22", Some("3145728"));
            window.sends(v["sent"].as_u64().unwrap() as usize);
            window.state().taken = v["before"].as_u64().unwrap();
            let heard = window.heard(&text(v["text"].as_str().unwrap()));
            match v["taken"].as_u64() {
                Some(taken) => assert_eq!((heard, window.taken()), (Heard::Own, Some(taken)), "{name}"),
                None => assert!(matches!(heard, Heard::Fault(_)), "{name}: {heard:?}"),
            }
            read += 1;
        }
        for v in doc["vectors"].as_array().unwrap().iter().filter(|v| v["kind"] == "hello") {
            let Some(hello) = v["text"].as_str() else { continue };
            let window = asked("/connect/h/22", None);
            assert_eq!(window.taken(), None, "before the hello");
            window.heard(&text(hello));
            assert_eq!(window.state().window, v["window"].as_u64().filter(|_| v["counts"] == true), "{hello}");
            read += 1;
        }
        assert!(read >= 8, "{read} vectors");
    }

    /// A hello counts as the first frame alone, and what went before it
    /// counts as sent.
    #[test]
    fn a_hello_is_the_first_frame_or_none() {
        let hello = r#"{"type":"hello","taken":"frame","window":3145728}"#;
        let late = asked("/connect/h/22", None);
        assert_eq!(late.heard(&Frame { fin: true, opcode: frame::OPCODE_BINARY, payload: Vec::new() }), Heard::Data);
        assert_eq!((late.heard(&text(hello)), late.taken()), (Heard::Data, None), "as a session with no option");
        assert_eq!(late.room_for(usize::MAX), Room::For(usize::MAX));
        let early = asked("/connect/h/22", None);
        early.sends(3 << 20);
        assert_eq!((early.heard(&text(hello)), early.taken()), (Heard::Own, Some(0)));
        assert_eq!(early.room_for(1), Room::Full);
        early.end();
        assert_eq!(early.room_for(1), Room::Ended);
    }

    /// The caller that asked for `?end=frame` itself reads the hello; a
    /// count is never its own.
    #[test]
    fn a_caller_of_the_end_frame_reads_the_hello_and_no_count() {
        let window = asked("/connect/h/22?end=frame", None);
        window.sends(5);
        let hello = r#"{"type":"hello","end":"frame","taken":"frame","window":3145728}"#;
        assert_eq!(window.heard(&text(hello)), Heard::Data);
        assert_eq!(window.heard(&text(r#"{"type":"taken","bytes":5}"#)), Heard::Own);
        assert_eq!(window.heard(&text(r#"{"type":"later"}"#)), Heard::Data);
        assert_eq!(window.taken(), Some(5));
    }

    /// A Worker counts and takes no end frame: its hello is the count's alone,
    /// also when both were asked. The caller then reads no hello, which is
    /// its word that there is no end frame here, and the window holds.
    #[test]
    fn a_hello_with_no_end_frame_is_no_hello_for_the_caller() {
        let window = asked("/connect/h/22?end=frame", None);
        window.sends(WORKER as usize);
        let hello = r#"{"type":"hello","taken":"frame","window":3145728}"#;
        assert_eq!(window.heard(&text(hello)), Heard::Own);
        assert_eq!(window.heard(&text(r#"{"type":"later"}"#)), Heard::Own);
        assert_eq!((window.taken(), window.room_for(1)), (Some(0), Room::Full));
    }

    /// The least window, with the most that a relay leaves uncounted, still
    /// has room for a part of any message; a smaller window is none.
    #[test]
    fn the_least_window_never_stands_still() {
        let least = asked("/connect/h/22", Some("131072"));
        least.sends(64 * 1024 - 1);
        assert_eq!(least.room_for(1 << 20), Room::For(64 * 1024));
        let less = asked("/connect/h/22", Some("131071"));
        assert_eq!((less.taken(), less.room_for(1 << 20)), (None, Room::For(1 << 20)));
    }
}
