//! The client's check of the build of a middleware, beside [`judge`]: the
//! Worker's vectors define `judge`, and a stale build that is `ok` passes
//! it. A client that gives a probe to a [`Table`] uses [`probe_fresh`].
//!
//! [`judge`]: super::judge
//! [`Table`]: super::Table

use serde_json::Value;

use super::{Reason, Relay, Settings, probe};
use crate::contract::{iroh, ssh, ts};

/// The contract version of `relay` in this build. The facts pin the same
/// version for each deployment (`relay-facts.json`, `pin.version`).
pub fn known_version(relay: Relay) -> &'static str {
    match relay {
        Relay::Ssh => ssh::VERSION,
        Relay::Ts => ts::VERSION,
        Relay::Iroh => iroh::VERSION,
    }
}

/// Each contract version (`YYYY-MM-DD-rN`) that `text` names, as a whole
/// word, in order, once each.
pub fn versions_in(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut found: Vec<&str> = Vec::new();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    for start in 0..bytes.len() {
        if start > 0 && word(bytes[start - 1]) {
            continue;
        }
        let Some(end) = version_at(bytes, start) else { continue };
        if bytes.get(end).is_some_and(|b| word(*b)) {
            continue;
        }
        let version = &text[start..end];
        if !found.contains(&version) {
            found.push(version);
        }
    }
    found
}

/// The end of a version that starts at `start`.
fn version_at(bytes: &[u8], start: usize) -> Option<usize> {
    let date = bytes.get(start..start + 12)?;
    let shape = date.iter().enumerate().all(|(i, b)| match i {
        4 | 7 | 10 => *b == b'-',
        11 => *b == b'r',
        _ => b.is_ascii_digit(),
    });
    let digits = bytes[start + 12..].iter().take_while(|b| b.is_ascii_digit()).count();
    (shape && digits > 0).then_some(start + 12 + digits)
}

/// The date and the revision of a text that is one version word.
fn parse(text: &str) -> Option<(&str, u64)> {
    (versions_in(text) == [text]).then(|| (&text[..10], text[12..].parse().unwrap_or(u64::MAX)))
}

/// The version that `/health` names for `relay`: `versions.RELAY` of a
/// build that serves several relays, else `contract`.
fn named_version(doc: &serde_json::Map<String, Value>, relay: Relay) -> Option<&str> {
    let key = match relay {
        Relay::Ssh => "ssh",
        Relay::Ts => "ts",
        Relay::Iroh => "iroh",
    };
    doc.get("versions").and_then(|v| v.get(key)).or_else(|| doc.get("contract")).and_then(Value::as_str)
}

/// A client's check of the build behind a `/health` answer that [`judge`]
/// accepts: a `service` that is not a service of the relays, or (for the
/// ssh relay) not the ssh relay's, and a contract version older than the
/// client's [`known_version`] make the middleware not fresh. A field that
/// the answer leaves out names nothing, so it does not refuse. A body that
/// is not a JSON object is [`Reason::NotJson`].
///
/// [`judge`]: super::judge
pub fn fresh(body: &[u8], relay: Relay) -> Result<(), Reason> {
    let doc: Value = serde_json::from_slice(body).map_err(|_| Reason::NotJson)?;
    let doc = doc.as_object().ok_or(Reason::NotJson)?;
    if let Some(named) = doc.get("service").and_then(Value::as_str) {
        // A build that serves the ssh road names its service at each name.
        let own = match relay {
            Relay::Ssh => &[ssh::SERVICE][..],
            _ => &[ssh::SERVICE, ts::SERVICE, iroh::SERVICE][..],
        };
        if !own.contains(&named) {
            return Err(Reason::Service(named.to_string()));
        }
    }
    let want = known_version(relay);
    if let Some(named) = named_version(doc, relay) {
        let older = match (parse(named), parse(want)) {
            (Some(named), Some(want)) => named < want,
            _ => true,
        };
        if older {
            return Err(Reason::Stale { named: named.to_string(), want });
        }
    }
    Ok(())
}

/// [`probe`], then [`fresh`]: the result of one GET of `/health` that a
/// client gives to `Table::observe`. A stale or wrong build is `down`.
pub fn probe_fresh(
    status: u16,
    body: &[u8],
    elapsed_ms: u64,
    relay: Relay,
    settings: &Settings,
) -> Result<u64, Reason> {
    let ms = probe(status, body, elapsed_ms, relay, settings)?;
    fresh(body, relay).map(|()| ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `/health` of `mw-lax-1` (T-4399): podssh 1.1.0-beta.3.
    const STALE: &str = r#"{"ok":true,"paused":false,"service":"tcp-ssh-relay","version":"podssh 1.1.0-beta.3","contract":"2026-10-03-r2"}"#;

    fn current() -> String {
        format!(
            r#"{{"ok":true,"paused":false,"roads":{{"forward":true,"derp":true,"iroh":true}},"service":"tcp-ssh-relay","contract":"{}","versions":{{"ssh":"{}","ts":"{}","iroh":"{}"}}}}"#,
            ssh::VERSION,
            ssh::VERSION,
            ts::VERSION,
            iroh::VERSION
        )
    }

    #[test]
    fn a_stale_build_is_not_fresh_at_each_relay() {
        for relay in Relay::ALL {
            let want = known_version(relay);
            assert_eq!(fresh(STALE.as_bytes(), relay), Err(Reason::Stale { named: "2026-10-03-r2".into(), want }));
            let down = probe_fresh(200, STALE.as_bytes(), 20, relay, &Settings::default());
            assert!(down.unwrap_err().to_string().contains("older than"), "{relay:?}");
            assert_eq!(super::super::judge(200, STALE.as_bytes(), relay), Ok(()), "judge alone passes it");
        }
    }

    #[test]
    fn a_current_build_is_fresh_and_keeps_its_time() {
        for relay in Relay::ALL {
            assert_eq!(probe_fresh(200, current().as_bytes(), 42, relay, &Settings::default()), Ok(42), "{relay:?}");
        }
    }

    #[test]
    fn a_newer_version_or_no_version_passes_and_another_service_does_not() {
        let newer = r#"{"ok":true,"contract":"2027-01-01-r1"}"#;
        let later_rev = format!(r#"{{"contract":"{}0"}}"#, ssh::VERSION);
        let none = r#"{"ok":true}"#;
        for body in [newer, &later_rev, none] {
            assert_eq!(fresh(body.as_bytes(), Relay::Ssh), Ok(()), "{body}");
        }
        let other = r#"{"ok":true,"service":"web"}"#;
        assert_eq!(fresh(other.as_bytes(), Relay::Ts), Err(Reason::Service("web".into())));
        let ts_at_ssh = format!(r#"{{"service":"{}"}}"#, ts::SERVICE);
        assert_eq!(fresh(ts_at_ssh.as_bytes(), Relay::Ssh), Err(Reason::Service(ts::SERVICE.into())));
        assert_eq!(fresh(ts_at_ssh.as_bytes(), Relay::Ts), Ok(()));
        let odd = r#"{"contract":"r8"}"#;
        assert!(matches!(fresh(odd.as_bytes(), Relay::Ssh), Err(Reason::Stale { .. })));
        assert_eq!(fresh(b"[]", Relay::Ssh), Err(Reason::NotJson));
    }
}
