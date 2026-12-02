//! `irc-welcome` against stand-in IRC servers over TCP and over TLS: a
//! server that sends a notice and a `PING`, wants its `PONG`, then welcomes
//! the nick with `001` and names its network in `005`; a server that bans
//! the client (`465`); a server that ends with `ERROR`; a server that
//! closes before its welcome; and an endpoint of another scheme.

use pod_testkit::stand::Io;

use crate::common::{NAME, endpoint, fact, file, one, raw, text, tls_raw};

/// What a stand-in server does after `NICK` and `USER`.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// A notice, a `PING`, then on its `PONG` the welcome, `005` and the end
    /// of the message of the day.
    Welcomes,
    /// A `465` (banned).
    Bans,
    /// An `ERROR` line.
    Ends,
    /// A notice, then a close.
    Closes,
}

fn line(io: &mut dyn Io) -> String {
    let mut bytes = Vec::new();
    let mut byte = [0u8; 1];
    while !bytes.ends_with(b"\n") && bytes.len() < 1024 && io.read(&mut byte).is_ok_and(|n| n == 1) {
        bytes.push(byte[0]);
    }
    String::from_utf8_lossy(&bytes).trim_end().to_string()
}

/// One session of a stand-in server of the network `StandNet`.
fn serve(io: &mut dyn Io, mode: Mode) {
    let (nick_line, user_line) = (line(io), line(io));
    let Some(nick) = nick_line.strip_prefix("NICK ") else { return };
    if !user_line.starts_with("USER ") {
        let _ = io.write_all(b"ERROR :no USER\r\n");
        return;
    }
    let _ = io.write_all(b":irc.stand NOTICE * :*** Looking up your hostname...\r\n");
    let answer = match mode {
        Mode::Bans => format!(":irc.stand 465 {nick} :You are banned from this server\r\n"),
        Mode::Ends => "ERROR :Closing Link: (Too many connections from your host)\r\n".to_string(),
        Mode::Closes => return,
        Mode::Welcomes => {
            let _ = io.write_all(b"PING :token-of-the-stand\r\n");
            if line(io) != "PONG :token-of-the-stand" {
                let _ = io.write_all(b"ERROR :Ping timeout\r\n");
                return;
            }
            format!(
                ":irc.stand 001 {nick} :Welcome to StandNet {nick}\r\n\
                 :irc.stand 005 {nick} CASEMAPPING=ascii NETWORK=StandNet :are supported by this server\r\n\
                 :irc.stand 376 {nick} :End of MOTD command\r\n"
            )
        }
    };
    let _ = io.write_all(answer.as_bytes());
    // The QUIT of the watch, or the end.
    let _ = line(io);
}

fn service(id: &str, scheme: &str, host: &str, port: u16, network: &str) -> String {
    let watch = "[[watch]]\nkind = \"irc-welcome\"\nendpoint = \"irc\"\nfact = \"network\"\n";
    file(id, &(endpoint("irc", scheme, host, port, "") + &fact("network", &format!("\"{network}\"")) + watch))
}

#[tokio::test]
async fn irc_welcome_holds_after_a_pong_and_reads_the_network_of_the_005() {
    pod_testkit::need_loopback!();
    let plain = raw(|io| serve(io, Mode::Welcomes));
    let report = one(&service("i1", "tcp", "127.0.0.1", plain.port(), "StandNet")).await;
    assert!(report.holds(), "{}", text(&report));
    assert!(text(&report).contains("(irc.stand) welcomed the nick psw"), "{}", text(&report));
    assert!(text(&report).contains("the network is StandNet"), "{}", text(&report));
    let tls = tls_raw(|io| serve(io, Mode::Welcomes));
    let report = one(&service("i2", "tls", NAME, tls.port(), "StandNet")).await;
    assert!(report.holds(), "{}", text(&report));
    let report = one(&service("i3", "tcp", "127.0.0.1", plain.port(), "OtherNet")).await;
    assert!(!report.holds(), "{}", text(&report));
    assert!(text(&report).contains("OtherNet") && text(&report).contains("StandNet"), "{}", text(&report));
}

#[tokio::test]
async fn irc_welcome_fails_on_a_ban_an_error_a_close_and_another_scheme() {
    pod_testkit::need_loopback!();
    for (id, mode, says) in [
        ("i4", Mode::Bans, "refused the registration"),
        ("i5", Mode::Ends, "Too many connections"),
        ("i6", Mode::Closes, "before its welcome"),
    ] {
        let server = raw(move |io| serve(io, mode));
        let report = one(&service(id, "tcp", "127.0.0.1", server.port(), "StandNet")).await;
        assert!(!report.holds() && text(&report).contains(says), "{id}: {}", text(&report));
    }
    let server = raw(|io| serve(io, Mode::Welcomes));
    let report = one(&service("i7", "wss", "127.0.0.1", server.port(), "StandNet")).await;
    assert!(!report.holds() && text(&report).contains("not tcp or tls"), "{}", text(&report));
}
