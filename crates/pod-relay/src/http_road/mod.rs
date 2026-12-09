//! The HTTP road (podssh T-319, PodUtils/podssh#55): a session of the forward road carried
//! by plain requests of HTTP/1.1, for a proxy that ends TLS for the relay's
//! name, refuses the WebSocket upgrade, and still carries requests and their
//! answers (the proxy of a Claude Code cloud container documents such a
//! refusal, podssh T-311). Its split form keeps two connections to the relay host,
//! one for the bytes down and one for the bytes up, which the operator's
//! ruling podssh Q44 allows on this road alone, once the upgrade was refused on the
//! way; the serial form, one request after another on one connection, is its
//! fallback.
//!
//! The wire, which podssh's relay role serves (`crate::serve::http_road`)
//! and [`client`] speaks:
//!
//! - `POST /v1/http/open/HOST/PORT[?family=4|6]`, with the forward token in
//!   `X-Relay-Token`: the role checks the target as `/connect/` does and
//!   dials it, then answers `200` with JSON: the session's id, its key, and
//!   its bounds (`batch_max`, `wait_max_ms`, `down_max`).
//! - Each later request names the session by its id in the path, and proves
//!   it by its key in `X-Session-Key`, never in a URL, as URLs go into logs.
//!   A wrong key and an id that the role does not know get the same `404`.
//! - Up: `POST /v1/http/s/ID/up?seq=N[&fin=1&total=BYTES]`, one whole
//!   batch, numbered from 0. `204` with `X-Seq: N` once the role stored it,
//!   never before. The same number again is the same batch, answered alike
//!   (`204`, `X-Seq: N`) and stored once, so a client sends a batch again,
//!   with the same body, until an answer comes. `X-Ack` is the number of
//!   batches that the target took; past a bounded window the role holds the
//!   answer, then refuses `full` (`503` with `Retry-After`). `fin=1` marks
//!   the last batch, after which the target gets TCP's half-close; `total`
//!   is the bytes up of the whole session, and a total that differs from
//!   the bytes stored ends the session `1002 count mismatch`.
//! - Down: `GET /v1/http/s/ID/down?at=OFFSET&wait=MS`: the target's bytes
//!   from OFFSET, which also says that each byte before it came, so the role
//!   forgets them. The role holds a bounded window of bytes that no request
//!   acknowledged, and reads the target no further until one does. An answer
//!   with bytes is `200` with `X-Offset`, and ends a moment after nothing more
//!   came, or at `down_max` bytes, so that a hop that holds an answer to its
//!   end holds a short one; with nothing for `wait`, a whole `204`. A body
//!   that a hop cut costs nothing: the next request names the offset that
//!   came.
//! - Serial: `POST /v1/http/s/ID/x?[seq=N&]at=OFFSET&wait=MS[&fin=1]`: a
//!   batch up when `seq` is given, as `up` takes it, and the bytes down from
//!   OFFSET in a whole answer, as `down` gives them. While the caller has
//!   not read the bytes down that the client holds, the serial form sends
//!   its batches by `up` alone, on the same connection.
//! - `POST /v1/http/s/ID/close` ends the session at once. The split and
//!   serial forms send it once when the caller goes before the end.
//! - One-POST: `POST /v1/http/one/HOST/PORT[?family=4|6]` with the forward
//!   token and a body in chunks, on one connection: the role answers `200`
//!   at once, in chunks, whose first bytes are [`MARK`]; then each chunk up
//!   goes to the target as it comes, and the target's bytes come down in
//!   chunks as they come. The body's last chunk is TCP's half-close to the
//!   target; the answer's last chunk is the target's end, or with the
//!   trailer `X-Close: CODE REASON` the end that it names (a planned stop
//!   of the host: `1012 relay restarting`); an answer with no last chunk is
//!   a cut. A hop that holds a body to its end holds the mark
//!   too, and the client then takes the split form ([`one`]). Where TLS
//!   chose `h2`, the form is one stream of HTTP/2: the same request with
//!   no `Transfer-Encoding`, its DATA up and the answer's DATA down with no
//!   chunks; the request's `END_STREAM` is the body's last chunk, the
//!   answer's is its last chunk, and a reset of the stream is a cut.
//! - A link of the resumable layer (PodUtils/podssh#287): `POST
//!   /v1/http/open-layer/HOST/PORT[?family=4|6]` and `POST
//!   /v1/http/one-layer/HOST/PORT[?family=4|6]` open a session as `open`
//!   and `one` do, but the role checks the target as `/v1/layer/` does and
//!   gives the session's bytes to its layer as one link: the bytes up
//!   start with the layer's handshake, a new session or a resume. Each new
//!   link is a new session of the road. The rest of the wire is the same.
//! - Once the session ended, `410` with `X-Close: CODE REASON`, the close
//!   codes and reasons of the forward road (`docs/relay.md`): `1000 target
//!   closed` once the client has each byte of a target that ended, with
//!   `X-Total`, the bytes down of the whole session. The client fails a
//!   `1000` whose total is not its offset, or that names none.
//! - A refusal of the role names its reason in `X-Refuse`: `full` (`503`,
//!   the same request again later), `unknown session` (`404`), `not
//!   allowed` (`403`); the client stops at once for the last two.
//!
//! The invariants 1 to 5 of PodUtils/podssh#55 and 6 to 10 of
//! PodUtils/podssh#221 hold on this wire; [`window`] keeps the role's side.

pub mod answer;
pub mod client;
pub mod conn;
pub mod one;
mod one_h2;
mod serial;
mod split;
pub mod window;

use std::time::Duration;

/// The one-POST form's path, before `HOST/PORT`.
pub use pod_relay_core::ssh::routes::path::HTTP_ONE as ONE;
/// The opens of a link of the resumable layer, before `HOST/PORT`.
pub use pod_relay_core::ssh::routes::path::{HTTP_ONE_LAYER as ONE_LAYER, HTTP_OPEN_LAYER as OPEN_LAYER};
/// The paths of the road, under the role's `/v1/`: the role's own
/// (`pod_relay_core::ssh::routes::path`).
pub use pod_relay_core::ssh::routes::path::{HTTP_OPEN as OPEN, HTTP_ROAD as PREFIX, HTTP_SESSION as SESSION};
/// The first bytes of the one-POST form's answer: no hop holds the answer,
/// nor the request's body.
pub const MARK: &[u8] = b"podssh-http-one 1\n";
/// The headers of the road.
pub const KEY: &str = "X-Session-Key";
pub const ACK: &str = "X-Ack";
pub const OFFSET: &str = "X-Offset";
pub const CLOSE: &str = "X-Close";
/// The number of the batch that an answer acknowledges.
pub const SEQ: &str = "X-Seq";
/// The reason of a refusal ([`window::Refusal`]).
pub const REFUSE: &str = "X-Refuse";
/// The bytes down of the whole session, at the end of its target.
pub const TOTAL: &str = "X-Total";

/// The largest batch that the role takes: a POST of the forward road's
/// session, which a hop holds whole.
pub const BATCH_MAX: usize = 256 * 1024;
/// The most bytes of one answer down.
pub const DOWN_MAX: usize = 1 << 20;
/// The longest wait of an answer down with nothing to send: below the 60 s
/// of the idle limits that PodUtils/podssh#54 names (an AWS load balancer, nginx),
/// and of a quick tunnel's node.
pub const WAIT_MAX: Duration = Duration::from_secs(25);

/// The forms of the road (podssh Q44, podssh T-622).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The bytes down on one connection and the bytes up on another, at once.
    Split,
    /// One exchange after another on one connection.
    Serial,
    /// One POST whose body is the way up and whose answer is the way down.
    One,
}

impl Form {
    /// The form's name, as `limits.http.forms` and a report give it.
    pub fn name(self) -> &'static str {
        match self {
            Form::Split => "split",
            Form::Serial => "serial",
            Form::One => "one",
        }
    }

    /// The form of `name`, in any case.
    pub fn parse(name: &str) -> Option<Form> {
        [Form::Split, Form::Serial, Form::One].into_iter().find(|f| f.name().eq_ignore_ascii_case(name.trim()))
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The forms that a host serves, as its `limits.http.forms` names them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Forms(u8);

impl Forms {
    /// The forms of `names`; a name that is no form is left out.
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Forms {
        Forms(names.into_iter().filter_map(Form::parse).fold(0, |bits, form| bits | form.bit()))
    }

    pub fn has(self, form: Form) -> bool {
        self.0 & form.bit() != 0
    }
}

/// What a request of a session asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Up,
    Down,
    Exchange,
    Close,
}

/// Which request of the road a path, with no query, is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Open,
    /// The one-POST form's request.
    One,
    /// The session's id, and what is asked of it.
    Session(String, Kind),
}

/// The route of `path`; `None` for a path of the road that names nothing.
pub fn route(path: &str) -> Option<Route> {
    if path.starts_with(OPEN) {
        return Some(Route::Open);
    }
    if path.starts_with(ONE) {
        return Some(Route::One);
    }
    let rest = path.strip_prefix(SESSION)?;
    let (id, what) = rest.split_once('/')?;
    if !is_id(id) {
        return None;
    }
    let kind = match what {
        "up" => Kind::Up,
        "down" => Kind::Down,
        "x" => Kind::Exchange,
        "close" => Kind::Close,
        _ => return None,
    };
    Some(Route::Session(id.to_string(), kind))
}

/// The route of the open of a link of the resumable layer: `Open` for
/// [`OPEN_LAYER`], `One` for [`ONE_LAYER`]. [`route`] gives `None` for
/// both, so that a role that serves no layer on the road answers `404`.
pub fn layer_route(path: &str) -> Option<Route> {
    if path.starts_with(OPEN_LAYER) {
        return Some(Route::Open);
    }
    path.starts_with(ONE_LAYER).then_some(Route::One)
}

/// Whether `id` is a session's id: 32 hex digits in lower case.
pub fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `key` is a session's key: 43 characters of base64url, so that it
/// cannot break a header.
pub fn is_key(key: &str) -> bool {
    key.len() == 43 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The words of a request's query.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Query {
    pub seq: Option<u64>,
    pub at: Option<u64>,
    pub wait_ms: Option<u64>,
    pub fin: bool,
    /// The bytes up of the whole session, with `fin`.
    pub total: Option<u64>,
}

/// The query of a request-target; a word that does not read is absent.
pub fn query(target: &str) -> Query {
    let mut q = Query::default();
    let Some((_, words)) = target.split_once('?') else { return q };
    for pair in words.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "seq" => q.seq = value.parse().ok(),
            "at" => q.at = value.parse().ok(),
            "wait" => q.wait_ms = value.parse().ok(),
            "fin" => q.fin = value == "1",
            "total" => q.total = value.parse().ok(),
            _ => {}
        }
    }
    q
}

/// `X-Close`'s value: the code, then the reason on one line.
pub fn close_value(code: u16, reason: &str) -> String {
    format!("{code} {}", pod_core::text::one_line(reason))
}

/// The last chunk of the one-POST form's answer at an end that is not the
/// target's: the trailer `X-Close` names its code and reason.
pub fn last_chunk_closed(code: u16, reason: &str) -> Vec<u8> {
    format!("0\r\n{CLOSE}: {}\r\n\r\n", close_value(code, reason)).into_bytes()
}

/// The code and the reason of an `X-Close`.
pub fn parse_close(value: &str) -> Option<(u16, String)> {
    let (code, reason) = value.trim().split_once(' ').unwrap_or((value.trim(), ""));
    Some((code.parse().ok()?, reason.trim().to_string()))
}

/// How a client of the road sizes its requests: from what `podssh doctor
/// --stream` measured of a path (podssh T-325) where a caller has it, never past the
/// role's own bounds, which its open names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tuning {
    /// The most bytes of a batch up.
    pub batch: usize,
    /// The wait of an answer down with nothing to send.
    pub wait: Duration,
    /// The longest pause of the serial form between two exchanges that
    /// carried nothing.
    pub poll_max: Duration,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { batch: BATCH_MAX, wait: Duration::from_secs(20), poll_max: Duration::from_secs(1) }
    }
}

impl Tuning {
    /// The default, under a path's cap on a body (half of it, as a hop's
    /// headers count too) and its limit on a quiet answer (two thirds of it).
    pub fn measured(body_cap: Option<u64>, quiet: Option<Duration>) -> Tuning {
        let mut tuning = Tuning::default();
        if let Some(cap) = body_cap {
            tuning.batch = tuning.batch.min((cap / 2) as usize).max(4096);
        }
        if let Some(quiet) = quiet {
            tuning.wait = tuning.wait.min(quiet * 2 / 3).max(Duration::from_secs(1));
        }
        tuning
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_path_of_the_road_has_its_route_and_another_none() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(route("/v1/http/open/github.com/22"), Some(Route::Open));
        assert_eq!(route("/v1/http/one/github.com/22"), Some(Route::One));
        assert_eq!(route("/v1/http/open-layer/github.com/22"), None);
        assert_eq!(layer_route("/v1/http/open-layer/github.com/22"), Some(Route::Open));
        assert_eq!(layer_route("/v1/http/one-layer/github.com/22"), Some(Route::One));
        assert_eq!(layer_route("/v1/http/open/github.com/22"), None);
        assert_eq!(route(&format!("/v1/http/s/{id}/up")), Some(Route::Session(id.into(), Kind::Up)));
        assert_eq!(route(&format!("/v1/http/s/{id}/down")), Some(Route::Session(id.into(), Kind::Down)));
        assert_eq!(route(&format!("/v1/http/s/{id}/x")), Some(Route::Session(id.into(), Kind::Exchange)));
        assert_eq!(route(&format!("/v1/http/s/{id}/close")), Some(Route::Session(id.into(), Kind::Close)));
        for bad in ["/v1/http/s/abc/up", "/v1/http/s/0123456789ABCDEF0123456789ABCDEF/up", "/v1/http/x", "/v1/http/"] {
            assert_eq!(route(bad), None, "{bad}");
        }
        assert_eq!(route(&format!("/v1/http/s/{id}/other")), None);
    }

    #[test]
    fn each_form_has_its_name_and_a_set_of_forms_reads_the_names() {
        for form in [Form::Split, Form::Serial, Form::One] {
            assert_eq!(Form::parse(form.name()), Some(form));
        }
        assert_eq!(Form::parse(" ONE "), Some(Form::One));
        assert_eq!(Form::parse("auto"), None);
        let forms = Forms::of(["split", "serial", "later"]);
        assert!(forms.has(Form::Split) && forms.has(Form::Serial) && !forms.has(Form::One));
        assert!(Forms::of(["one"]).has(Form::One) && !Forms::default().has(Form::Split));
        assert_eq!(MARK.len(), 18);
    }

    #[test]
    fn a_query_reads_its_numbers_and_leaves_what_does_not_read() {
        let q = query("/v1/http/s/x/x?seq=7&at=1048576&wait=250&fin=1&total=9");
        assert_eq!(q, Query { seq: Some(7), at: Some(1 << 20), wait_ms: Some(250), fin: true, total: Some(9) });
        assert_eq!(query("/p"), Query::default());
        let odd = query("/p?seq=-1&at=x&fin=yes&other=2");
        assert_eq!((odd.seq, odd.at, odd.fin), (None, None, false));
    }

    #[test]
    fn a_close_says_its_code_and_its_reason_on_one_line() {
        assert_eq!(close_value(1001, "idle timeout"), "1001 idle timeout");
        assert_eq!(parse_close("1001 idle timeout"), Some((1001, "idle timeout".into())));
        assert_eq!(parse_close("1000"), Some((1000, String::new())));
        assert_eq!(parse_close("soon"), None);
        assert!(!close_value(1011, "write failed:\r\nX: y").contains('\n'));
    }

    #[test]
    fn a_measured_path_shrinks_the_batch_and_the_wait_and_never_grows_them() {
        let small = Tuning::measured(Some(1 << 20), Some(Duration::from_secs(9)));
        assert_eq!((small.batch, small.wait), (BATCH_MAX, Duration::from_secs(6)));
        let capped = Tuning::measured(Some(64 * 1024), None);
        assert_eq!(capped.batch, 32 * 1024);
        assert_eq!(Tuning::measured(Some(100), Some(Duration::from_millis(10))).batch, 4096);
        assert_eq!(Tuning::measured(None, Some(Duration::from_millis(10))).wait, Duration::from_secs(1));
        assert_eq!(Tuning::measured(None, Some(Duration::from_secs(600))), Tuning::default());
        assert!(is_key("abcdefghijklmnopqrstuvwxyzABCDEFGHIJ-_01234") && !is_key("short"));
    }
}
