//! The owner's sshd on the relay's own port (podssh T-644, GitHub #142): a
//! connection of the listener whose first four bytes are `SSH-`, the start
//! of an SSH client's version line (RFC 4253, section 4.2), goes to that
//! sshd with its bytes untouched; each other start goes on as before, to
//! TLS or to the cleartext road. This module judges the first bytes; the
//! caller peeks them, so that the sshd reads the client's line whole.
//!
//! A client that waits for the server's line before it sends its own is
//! never routed: the relay speaks for no sshd, and a port scanner's silence
//! dials nothing.

/// The start of each SSH client's version line, `SSH-2.0-...` (RFC 4253,
/// section 4.2): no method of HTTP and no record of TLS begins so.
pub const START: &[u8; 4] = b"SSH-";

/// The client's one line where the sshd does not answer: a line before any
/// version line, which RFC 4253 (section 4.2) lets a server send and which
/// an SSH client may show; it names no address of the relay's host.
pub const NO_SSHD: &[u8] = b"podrelay serve: the sshd of this port does not answer\r\n";

/// Whether the first bytes of a connection open SSH: `Some(true)` once four
/// are `SSH-`, `Some(false)` once one differs, `None` for a part of `SSH-`
/// that waits for more. A client sends no line before its version line, and
/// this chooses a road for a client: it is no judge of a server, which may
/// greet first.
pub fn judge(bytes: &[u8]) -> Option<bool> {
    let seen = &bytes[..bytes.len().min(START.len())];
    if !START.starts_with(seen) {
        return Some(false);
    }
    (seen.len() == START.len()).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_bytes_of_ssh_decide_and_another_start_decides_at_once() {
        for ssh in [&b"SSH-"[..], b"SSH-2.0-OpenSSH_9.6\r\n", b"SSH-1.99-old"] {
            assert_eq!(judge(ssh), Some(true), "{ssh:?}");
        }
        // TLS's record of a handshake, a method of HTTP, and a start that
        // leaves SSH's at its second, third or fourth byte.
        for other in [&[0x16u8, 0x03, 0x01][..], b"GET /health", b"POST", b"SEARCH", b"SSX", b"SSH_", b"ssh-"] {
            assert_eq!(judge(other), Some(false), "{other:?}");
        }
    }

    #[test]
    fn part_of_the_start_waits_for_more() {
        for part in [&b""[..], b"S", b"SS", b"SSH"] {
            assert_eq!(judge(part), None, "{part:?}");
        }
    }
}
