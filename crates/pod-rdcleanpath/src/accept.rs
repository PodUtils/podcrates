//! The sans-IO acceptor: bytes of the client in, one whole RDCleanPath
//! request out.
//!
//! A request can span several WebSocket messages. The acceptor keeps the
//! bytes until the DER header gives the length and the whole PDU is there.
//! A PDU longer than [`Limits::max_pdu`] is refused before its body is read.
//! Bytes after the PDU are the first bytes of RDP: they are given back in
//! [`Request::leftover`], at most [`Limits::max_leftover`] of them.
//!
//! The client has no credential at this point. Thus [`Acceptor::push`] checks
//! each bound before it copies a byte, and it copies each byte one time. The
//! message itself is in the memory of the WebSocket reader: set the bound of
//! that reader to [`Limits::max_message`].

use std::fmt;
use std::time::Duration;

use ironrdp_rdcleanpath::{DetectionResult, RDCleanPathPdu, VERSION_1};

use crate::x224::is_connection_request;

/// The bounds of one request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// The largest PDU that is read. A request of IronRDP's web client is
    /// about 300 bytes; a preconnection blob adds its own length.
    pub max_pdu: usize,
    /// The most bytes after the PDU, in the message that ends it. A client
    /// that waits for the response sends none.
    pub max_leftover: usize,
    /// The time from the accept of the WebSocket to the whole request, and
    /// the time for the RDP server's X.224 confirm and TLS handshake
    /// (each one, in `io` and `proxy`), and the time to send each answer.
    pub deadline: Duration,
    /// The largest TPKT (X.224 confirm) that is read from the RDP server.
    pub max_tpkt: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_pdu: 64 * 1024, max_leftover: 16 * 1024, deadline: Duration::from_secs(15), max_tpkt: 1024 }
    }
}

impl Limits {
    /// The largest message that a request can need: the bound for the
    /// WebSocket reader until the request is read.
    pub fn max_message(&self) -> usize {
        self.max_pdu.saturating_add(self.max_leftover)
    }
}

/// A whole request, as the client sent it.
#[derive(Clone, Eq, PartialEq)]
pub struct Request {
    /// The destination that the client names. The [`Policy`](crate::Policy)
    /// decides; it is never dialled as is.
    pub destination: String,
    /// The `proxy_auth` field: the token (ticket) of the client. The caller
    /// checks it.
    pub token: String,
    /// The `server_auth` field (not used by IronRDP).
    pub server_auth: Option<String>,
    /// The preconnection blob (Hyper-V's VM id, for example).
    pub preconnection_blob: Option<String>,
    /// The X.224 connection request: one whole TPKT, and nothing after it.
    pub x224: Vec<u8>,
    /// The bytes that followed the PDU: the start of RDP.
    pub leftover: Vec<u8>,
}

impl fmt::Debug for Request {
    // The token and the blob are credentials: their length only.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("destination", &self.destination)
            .field("token_len", &self.token.len())
            .field("server_auth", &self.server_auth.as_ref().map(String::len))
            .field("preconnection_blob_len", &self.preconnection_blob.as_ref().map(String::len))
            .field("x224_len", &self.x224.len())
            .field("leftover_len", &self.leftover.len())
            .finish()
    }
}

/// Why a request was refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AcceptError {
    /// The PDU, the bytes after it, or both are longer than their bound.
    TooLarge { len: usize, max: usize },
    /// The bytes are not an RDCleanPath PDU of version 1.
    NotRdCleanPath,
    /// The DER is not valid.
    Decode(String),
    /// A field that a request must have is absent.
    Missing(&'static str),
    /// The X.224 field is not exactly one connection request.
    NotConnectionRequest,
    /// The PDU is a form that this acceptor does not take (a response, an
    /// error, or a VMConnect request with no X.224).
    Unsupported(&'static str),
    /// [`Acceptor::push`] was called after it gave the request.
    Finished,
    /// The client closed before the whole request.
    Closed,
    /// The request did not come in time (`io`).
    TimedOut,
}

impl AcceptError {
    /// The HTTP status of the error PDU that answers this failure.
    pub fn http_status(&self) -> u16 {
        match self {
            Self::TooLarge { .. } => 413,
            Self::TimedOut => 408,
            _ => 400,
        }
    }
}

impl fmt::Display for AcceptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { len, max } => write!(f, "RDCleanPath request of {len} bytes (max {max})"),
            Self::NotRdCleanPath => f.write_str("not an RDCleanPath PDU of version 1"),
            Self::Decode(e) => write!(f, "RDCleanPath DER: {e}"),
            Self::Missing(field) => write!(f, "RDCleanPath request without {field}"),
            Self::NotConnectionRequest => f.write_str("RDCleanPath X.224 field is not one connection request"),
            Self::Unsupported(what) => write!(f, "RDCleanPath {what} is not accepted"),
            Self::Finished => f.write_str("RDCleanPath request already read"),
            Self::Closed => f.write_str("closed before the RDCleanPath request"),
            Self::TimedOut => f.write_str("no RDCleanPath request in time"),
        }
    }
}

impl std::error::Error for AcceptError {}

/// The acceptor of one connection.
#[derive(Debug)]
pub struct Acceptor {
    limits: Limits,
    buf: Vec<u8>,
    finished: bool,
}

impl Acceptor {
    pub fn new(limits: Limits) -> Self {
        Self { limits, buf: Vec::new(), finished: false }
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Adds bytes of the client. `Ok(None)`: more bytes are necessary.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<Request>, AcceptError> {
        if self.finished {
            return Err(AcceptError::Finished);
        }
        let Limits { max_pdu, max_leftover, .. } = self.limits;
        let have = self.buf.len().saturating_add(bytes.len());
        if have > self.limits.max_message() {
            return Err(AcceptError::TooLarge { len: have, max: self.limits.max_message() });
        }
        // The DER header alone gives the length: the bounds hold before the
        // body comes, and before a copy of it.
        let mut head = [0u8; MAX_HEADER];
        let n = have.min(MAX_HEADER);
        head.iter_mut().zip(self.buf.iter().chain(bytes)).for_each(|(to, from)| *to = *from);
        let total = match sequence_len(&head[..n]) {
            Header::NotSequence => return Err(AcceptError::NotRdCleanPath),
            Header::Short => {
                self.buf.extend_from_slice(bytes);
                return Ok(None);
            }
            Header::Len(total) if total > max_pdu => return Err(AcceptError::TooLarge { len: total, max: max_pdu }),
            Header::Len(total) => total,
        };
        let after = have.saturating_sub(total);
        if after > max_leftover {
            return Err(AcceptError::TooLarge { len: after, max: max_leftover });
        }
        // `buf` never holds a byte after the PDU, so the cut is in `bytes`.
        let (pdu, leftover) = bytes.split_at(bytes.len() - after);
        self.buf.extend_from_slice(pdu);
        match RDCleanPathPdu::detect(&self.buf) {
            DetectionResult::Detected { total_length, .. } if total_length == total => {}
            DetectionResult::NotEnoughBytes if have < total => {}
            _ => return Err(AcceptError::NotRdCleanPath),
        }
        if have < total {
            return Ok(None);
        }
        let pdu = RDCleanPathPdu::from_der(&self.buf).map_err(|e| AcceptError::Decode(e.to_string()))?;
        self.buf = Vec::new();
        self.finished = true;
        request_of(pdu, leftover.to_vec())
    }
}

/// The tag, the length of the length, and at most three bytes of length.
const MAX_HEADER: usize = 5;

enum Header {
    NotSequence,
    Short,
    Len(usize),
}

/// The whole length of a DER SEQUENCE from its first bytes.
fn sequence_len(buf: &[u8]) -> Header {
    const SEQUENCE: u8 = 0x30;
    match buf {
        [] => Header::Short,
        [t, ..] if *t != SEQUENCE => Header::NotSequence,
        [_] => Header::Short,
        [_, l, ..] if *l < 0x80 => Header::Len(2 + usize::from(*l)),
        // Long form: 1 to 3 bytes of length (a PDU of 16 MiB at most).
        [_, l, rest @ ..] => {
            let n = usize::from(*l & 0x7F);
            if n == 0 || n > 3 {
                return Header::NotSequence;
            }
            if rest.len() < n {
                return Header::Short;
            }
            let len = rest[..n].iter().fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
            Header::Len(2 + n + len)
        }
    }
}

fn request_of(pdu: RDCleanPathPdu, leftover: Vec<u8>) -> Result<Option<Request>, AcceptError> {
    if pdu.version != VERSION_1 {
        return Err(AcceptError::NotRdCleanPath);
    }
    if pdu.error.is_some() || pdu.server_cert_chain.is_some() || pdu.server_addr.is_some() {
        return Err(AcceptError::Unsupported("response or error"));
    }
    let Some(x224) = pdu.x224_connection_pdu else {
        return Err(AcceptError::Unsupported("VMConnect request"));
    };
    // The bytes go to the RDP server before its certificate is known.
    if !is_connection_request(x224.as_bytes()) {
        return Err(AcceptError::NotConnectionRequest);
    }
    let destination = pdu.destination.ok_or(AcceptError::Missing("destination"))?;
    let token = pdu.proxy_auth.ok_or(AcceptError::Missing("proxy_auth"))?;
    Ok(Some(Request {
        destination,
        token,
        server_auth: pdu.server_auth,
        preconnection_blob: pdu.preconnection_blob,
        x224: x224.as_bytes().to_vec(),
        leftover,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_bytes(token: &str) -> Vec<u8> {
        let x224 = vec![3, 0, 0, 19, 14, 0xE0, 0, 0, 0, 0, 0, 1, 0, 8, 0, 3, 0, 0, 0];
        RDCleanPathPdu::new_request(x224, "127.0.0.1:3389".into(), token.into(), None)
            .and_then(|p| p.to_der())
            .expect("encode")
    }

    #[test]
    fn a_request_in_one_piece_is_read() {
        let mut a = Acceptor::new(Limits::default());
        let r = a.push(&request_bytes("t1")).unwrap().expect("whole");
        assert_eq!(r.destination, "127.0.0.1:3389");
        assert_eq!(r.token, "t1");
        assert_eq!(r.x224.len(), 19);
        assert!(r.leftover.is_empty());
        assert_eq!(a.push(b"x"), Err(AcceptError::Finished));
    }

    #[test]
    fn a_request_in_single_bytes_is_read_and_the_rest_is_kept() {
        let mut bytes = request_bytes("t2");
        let n = bytes.len();
        bytes.extend_from_slice(b"RDP");
        let mut a = Acceptor::new(Limits::default());
        for b in &bytes[..n - 1] {
            assert_eq!(a.push(std::slice::from_ref(b)), Ok(None));
        }
        let r = a.push(&bytes[n - 1..]).unwrap().expect("whole");
        assert_eq!(r.leftover, b"RDP");
    }

    #[test]
    fn a_pdu_over_the_bound_is_refused_from_its_header() {
        let bytes = request_bytes(&"x".repeat(4000));
        let mut a = Acceptor::new(Limits { max_pdu: 1000, ..Limits::default() });
        let e = a.push(&bytes[..8]).unwrap_err();
        assert!(matches!(e, AcceptError::TooLarge { max: 1000, .. }), "{e:?}");
        assert_eq!(e.http_status(), 413);
    }

    /// A refusal of a client with no credential copies nothing.
    #[test]
    fn a_message_over_a_bound_is_refused_before_a_copy() {
        let limits = Limits { max_pdu: 1000, max_leftover: 100, ..Limits::default() };
        let whole = request_bytes("t");
        let long = |n: usize| [whole.clone(), vec![0u8; n]].concat();
        let cases = [
            ("a short PDU and a large suffix", long(8 << 20), limits.max_message()),
            ("a suffix one byte over its bound", long(101), 100),
            ("no PDU", vec![0x30; 8 << 20], limits.max_message()),
            ("a header that gives a large PDU", request_bytes(&"x".repeat(1000)), 1000),
        ];
        for (what, bytes, bound) in cases {
            let mut a = Acceptor::new(limits);
            let e = a.push(&bytes).unwrap_err();
            assert!(matches!(e, AcceptError::TooLarge { max, .. } if max == bound), "{what}: {e:?}");
            assert_eq!(a.buf.capacity(), 0, "{what}: the acceptor copied bytes");
            // The same in two messages: the first one alone stays.
            let mut a = Acceptor::new(limits);
            assert_eq!(a.push(&bytes[..1]), Ok(None), "{what}");
            let kept = a.buf.capacity();
            assert!(matches!(a.push(&bytes[1..]), Err(AcceptError::TooLarge { .. })), "{what}");
            assert_eq!(a.buf.capacity(), kept, "{what}: the acceptor copied bytes");
        }
        let r = Acceptor::new(limits).push(&long(100)).unwrap().expect("at the bound");
        assert_eq!(r.leftover.len(), 100);
    }

    #[test]
    fn an_x224_field_that_is_not_one_connection_request_is_refused() {
        let one = vec![3, 0, 0, 19, 14, 0xE0, 0, 0, 0, 0, 0, 1, 0, 8, 0, 3, 0, 0, 0];
        let with = |at: usize, v: u8| {
            let mut x = one.clone();
            x[at] = v;
            x
        };
        let cases = [
            ("empty", vec![]),
            ("cut", one[..18].to_vec()),
            ("two requests", [one.clone(), one.clone()].concat()),
            ("bytes after it", [one.clone(), vec![0x16, 3, 1]].concat()),
            ("another version", with(0, 4)),
            ("another length", with(3, 18)),
            ("another length of the header", with(4, 13)),
            ("a confirm", with(5, 0xD0)),
            ("data", with(5, 0xF0)),
        ];
        for (what, x224) in cases {
            let bytes = RDCleanPathPdu::new_request(x224, "localhost".into(), "t".into(), None).unwrap();
            let got = Acceptor::new(Limits::default()).push(&bytes.to_der().unwrap());
            assert_eq!(got, Err(AcceptError::NotConnectionRequest), "{what}");
        }
    }

    #[test]
    fn other_bytes_are_refused() {
        let mut a = Acceptor::new(Limits::default());
        assert_eq!(a.push(b"GET / HTTP/1.1\r\n"), Err(AcceptError::NotRdCleanPath));
    }

    #[test]
    fn a_response_is_refused() {
        let bytes = RDCleanPathPdu::new_response("a".into(), vec![1, 2], [vec![3]]).unwrap().to_der().unwrap();
        let mut a = Acceptor::new(Limits::default());
        assert_eq!(a.push(&bytes), Err(AcceptError::Unsupported("response or error")));
    }

    #[test]
    fn a_vmconnect_request_is_refused() {
        let bytes =
            RDCleanPathPdu::new_vmconnect_request("h".into(), "t".into(), "vm".into()).unwrap().to_der().unwrap();
        let mut a = Acceptor::new(Limits::default());
        assert_eq!(a.push(&bytes), Err(AcceptError::Unsupported("VMConnect request")));
    }

    #[test]
    fn the_debug_form_hides_the_token() {
        let mut a = Acceptor::new(Limits::default());
        let r = a.push(&request_bytes("secret-ticket")).unwrap().unwrap();
        let shown = format!("{r:?}");
        assert!(!shown.contains("secret-ticket"), "{shown}");
        assert!(shown.contains("token_len: 13"), "{shown}");
    }
}
