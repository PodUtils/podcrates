//! `irc-welcome`: an IRC server takes the registration of a client. After
//! `NICK` and `USER`, the server sends `001` (RPL_WELCOME; RFC 2812, 3.1
//! and 5.1). An IRC road of a consumer (podnet's `irc://HOST:PORT/CHANNEL`)
//! does this registration first, so a server that welcomes the watch is one
//! that the road can start on. With `fact`, the network name of the
//! server's `005` (RPL_ISUPPORT, `NETWORK=`) is the text of the fact. The
//! watch answers each `PING` with its `PONG`, joins no channel, sends no
//! message and ends with `QUIT`.

use pod_core::entropy::{Entropy, OsEntropy};
use pod_services::{Service, Watch};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::args::{Args, hex, named};
use crate::{Checked, Finding, Net, Outcome};

/// The longest line that the watch reads: 512 bytes of a message and 8191
/// of IRCv3 tags.
const LINE_MOST: usize = 512 + 8191;
/// The most lines before the welcome and its end: the notices of a
/// lookup, a long message of the day.
const LINES_MOST: usize = 1000;

/// One line of IRC: its source (the prefix with no `:`), its command, and
/// its parameters (the last one with no `:`). The tags are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub source: Option<String>,
    pub command: String,
    pub params: Vec<String>,
}

/// The line of `text`, or none when it has no command.
pub fn parse(text: &str) -> Option<Line> {
    let mut rest = text.trim_end_matches(['\r', '\n']);
    if let Some(tagged) = rest.strip_prefix('@') {
        rest = tagged.split_once(' ')?.1.trim_start_matches(' ');
    }
    let mut source = None;
    if let Some(prefixed) = rest.strip_prefix(':') {
        let (from, after) = prefixed.split_once(' ')?;
        source = Some(from.to_string());
        rest = after.trim_start_matches(' ');
    }
    let (command, mut tail) = rest.split_once(' ').unwrap_or((rest, ""));
    if command.is_empty() {
        return None;
    }
    let mut params = Vec::new();
    loop {
        tail = tail.trim_start_matches(' ');
        if tail.is_empty() {
            break;
        }
        if let Some(trailing) = tail.strip_prefix(':') {
            params.push(trailing.to_string());
            break;
        }
        let (param, after) = tail.split_once(' ').unwrap_or((tail, ""));
        params.push(param.to_string());
        tail = after;
    }
    Some(Line { source, command: command.to_ascii_uppercase(), params })
}

/// The value of `NETWORK=` in a `005` line, or none.
pub fn network(line: &Line) -> Option<&str> {
    // The first parameter is the nick, the last one the text.
    let tokens = line.params.get(1..line.params.len().saturating_sub(1))?;
    tokens.iter().find_map(|t| t.strip_prefix("NETWORK="))
}

/// What the server gave to the registration.
#[derive(Debug, Default)]
struct Welcome {
    /// The source of the `001`.
    server: String,
    /// The network name of the `005`, if one came.
    network: Option<String>,
}

/// `irc-welcome`: the endpoint (scheme `tcp`, or `tls` with a verified
/// name) welcomes a registration; with `fact`, the network name of its
/// `005` is the fact.
pub async fn welcome(service: &Service, watch: &Watch, net: &Net) -> Checked {
    let args = Args::new(service, watch);
    let (endpoint, fact) = (args.endpoint()?, args.opt_fact("fact")?);
    let at = endpoint.authority();
    let mut suffix = [0u8; 3];
    OsEntropy.fill(&mut suffix).map_err(|_| Finding::failed("the system gave no random bytes"))?;
    // Nine characters: the longest nick that RFC 2812 takes.
    let nick = format!("psw{}", hex(&suffix));
    let (host, port) = (endpoint.host(), endpoint.port());
    let to_network = fact.is_some();
    let registered = match endpoint.scheme() {
        "tcp" => register(net.tcp(host, port).await?, &nick, &at, to_network, net).await?,
        "tls" => register(net.tls(host, port, endpoint.server_name()).await?, &nick, &at, to_network, net).await?,
        other => {
            let why = format!("the endpoint {} is of the scheme {other}, not tcp or tls", endpoint.name());
            return Err(Finding::failed(why));
        }
    };
    let mut out = Outcome::default();
    out.saw(format!("{at} ({}) welcomed the nick {nick}", registered.server));
    if let Some(fact) = fact {
        let file = fact.value().as_text().unwrap_or_default();
        match registered.network.as_deref() {
            Some(now) if now == file => out.saw(format!("the network is {now}")),
            now => out.found(Finding::moved(named(fact), file, now.unwrap_or("no NETWORK in 005"))),
        }
    }
    Ok(out)
}

/// The registration of `nick` over `io` within the bound of `net`: the
/// welcome, and with `to_network` the lines up to the network name or the
/// end of the message of the day. Then `QUIT`.
async fn register<S>(mut io: S, nick: &str, at: &str, to_network: bool, net: &Net) -> Result<Welcome, Finding>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let hello = format!("NICK {nick}\r\nUSER {nick} 0 * :pod-services-watch\r\n");
    io.write_all(hello.as_bytes()).await.map_err(|e| Finding::failed(format!("the registration to {at}: {e}")))?;
    let welcome = tokio::time::timeout(net.limit, read(&mut io, at, to_network))
        .await
        .map_err(|_| Finding::failed(format!("{at} gave no welcome (001) within {:?}", net.limit)))??;
    // The end of the session: the server may close first.
    let _ = io.write_all(b"QUIT :pod-services-watch\r\n").await;
    let _ = io.shutdown().await;
    Ok(welcome)
}

/// The lines of the server up to the welcome (and the network name, or the
/// end of the message of the day, with `to_network`). A `PING` gets its
/// `PONG`.
async fn read<S>(io: &mut S, at: &str, to_network: bool) -> Result<Welcome, Finding>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut welcome: Option<Welcome> = None;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    for _ in 0..LINES_MOST {
        let end = loop {
            if let Some(end) = bytes.iter().position(|b| *b == b'\n') {
                break end;
            }
            if bytes.len() > LINE_MOST {
                return Err(Finding::failed(format!("{at} sent a line of more than {LINE_MOST} bytes")));
            }
            let n = io.read(&mut chunk).await.map_err(|e| Finding::failed(format!("{at} ended the session: {e}")))?;
            if n == 0 {
                return match welcome {
                    Some(welcome) if to_network => Ok(welcome),
                    _ => Err(Finding::failed(format!("{at} closed the session before its welcome (001)"))),
                };
            }
            bytes.extend_from_slice(&chunk[..n]);
        };
        let text = String::from_utf8_lossy(&bytes[..end]).into_owned();
        bytes.drain(..=end);
        let Some(line) = parse(&text) else { continue };
        let said = || pod_core::text::one_line(text.trim_end());
        match line.command.as_str() {
            "PING" => {
                let token = line.params.last().map_or("", String::as_str);
                let pong = format!("PONG :{token}\r\n");
                io.write_all(pong.as_bytes()).await.map_err(|e| Finding::failed(format!("the PONG to {at}: {e}")))?;
            }
            "ERROR" => return Err(Finding::failed(format!("{at} ended the registration: {:?}", said()))),
            "001" => {
                let server = line.source.clone().unwrap_or_else(|| at.to_string());
                let got = Welcome { server, network: None };
                if !to_network {
                    return Ok(got);
                }
                welcome = Some(got);
            }
            "005" if welcome.is_some() => {
                if let (Some(got), Some(name)) = (welcome.as_mut(), network(&line)) {
                    got.network = Some(name.to_string());
                    return Ok(welcome.unwrap_or_default());
                }
            }
            // The end of the message of the day, or no message of the day.
            "376" | "422" if welcome.is_some() => return Ok(welcome.unwrap_or_default()),
            code if welcome.is_none() && is_refusal(code) => {
                return Err(Finding::failed(format!("{at} refused the registration: {:?}", said())));
            }
            _ => {}
        }
    }
    Err(Finding::failed(format!("{at} sent {LINES_MOST} lines and no end of its welcome")))
}

/// True for a numeric reply of an error (400 to 599).
fn is_refusal(code: &str) -> bool {
    code.len() == 3 && code.parse::<u16>().is_ok_and(|n| (400..600).contains(&n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_gives_its_source_its_command_and_its_parameters() {
        let line = parse("@time=1 :irc.test 005 nick NETWORK=Test CASEMAPPING=ascii :are supported\r\n").unwrap();
        assert_eq!(line.source.as_deref(), Some("irc.test"));
        assert_eq!(line.command, "005");
        assert_eq!(line.params, ["nick", "NETWORK=Test", "CASEMAPPING=ascii", "are supported"]);
        assert_eq!(network(&line), Some("Test"));
        let ping = parse("ping :abc def").unwrap();
        assert_eq!((ping.source, ping.command.as_str(), ping.params), (None, "PING", vec!["abc def".to_string()]));
        assert_eq!(parse(":only-a-source"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn the_text_of_a_005_names_no_network() {
        let line = parse(":irc.test 005 nick CHANTYPES=# :NETWORK=Text").unwrap();
        assert_eq!(network(&line), None);
    }

    #[test]
    fn only_a_numeric_of_400_to_599_is_a_refusal() {
        assert!(is_refusal("433") && is_refusal("465") && is_refusal("599"));
        assert!(!is_refusal("001") && !is_refusal("376") && !is_refusal("600") && !is_refusal("NOTICE"));
    }
}
