//! The limits of a session of the ssh road that `podrelay serve` moves:
//! podssh's `--keepalive`, `--idle`, `--session-hours`, `--max-session-mib`
//! and `--connect`, with the same names and bounds. The defaults are the
//! limits of the contract. A value above a default moves the cut of this
//! host alone: a client keeps its own lower budget, as it lowers each
//! budget to what `/relays.json` publishes; a client that names this host
//! takes a larger cap of a session, or none for `unlimited`.

use std::time::Duration;

use pod_relay_core::contract::ssh::{LIMITS, flow};
use pod_relay_serve::ssh::Limits;

/// The defaults, in the units of the flags.
const KEEPALIVE: u64 = flow::KEEPALIVE_MS / 1000;
const IDLE: u64 = LIMITS.idle_timeout_ms / 1000;
const HOURS: u64 = LIMITS.max_session_ms / 3_600_000;
const MIB: u64 = LIMITS.max_session_bytes >> 20;
const CONNECT: u64 = LIMITS.connect_timeout_ms / 1000;
/// The largest `--max-session-mib` that is a number.
const MIB_MOST: u64 = 4096;

/// The flags of the limits of a session.
#[derive(clap::Args, Debug, Clone)]
pub struct Session {
    /// Send each client of the ssh road an empty frame each SECS seconds,
    /// from 1 to 3600.
    #[arg(long, value_name = "SECS", default_value_t = KEEPALIVE,
        value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub keepalive: u64,
    /// End a link of the ssh road after SECS seconds with no payload either
    /// way, from 1 to 86400. A session of the resumable layer continues on a
    /// new link.
    #[arg(long, value_name = "SECS", default_value_t = IDLE,
        value_parser = clap::value_parser!(u64).range(1..=86_400))]
    pub idle: u64,
    /// End a session of the ssh road after HOURS hours, from 1 to 168.
    #[arg(long, value_name = "HOURS", default_value_t = HOURS,
        value_parser = clap::value_parser!(u64).range(1..=168))]
    pub session_hours: u64,
    /// End a session of the ssh road after MIB MiB of payload, both ways
    /// together, from 1 to 4096, or unlimited for no cap. A client that
    /// names this host takes a cap above the default.
    #[arg(long, value_name = "MIB", default_value_t = Cap::Mib(MIB))]
    pub max_session_mib: Cap,
    /// Wait SECS seconds for the dial of a target before the upgrade, from
    /// 1 to 120.
    #[arg(long, value_name = "SECS", default_value_t = CONNECT,
        value_parser = clap::value_parser!(u64).range(1..=120))]
    pub connect: u64,
}

/// The cap of the payload of a session: MiB, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Mib(u64),
    Unlimited,
}

impl Cap {
    /// The cap in bytes; [`pod_relay::relay::UNLIMITED`] for none, which
    /// `/relays.json` publishes as the largest whole number.
    pub fn bytes(self) -> u64 {
        match self {
            Cap::Mib(mib) => mib << 20,
            Cap::Unlimited => pod_relay::relay::UNLIMITED,
        }
    }
}

impl std::str::FromStr for Cap {
    type Err = String;

    fn from_str(text: &str) -> Result<Cap, String> {
        let word = text.trim();
        if word.eq_ignore_ascii_case("unlimited") {
            return Ok(Cap::Unlimited);
        }
        match word.parse::<u64>() {
            Ok(mib @ 1..=MIB_MOST) => Ok(Cap::Mib(mib)),
            _ => Err(format!("{text:?} is not MiB from 1 to {MIB_MOST}, or unlimited")),
        }
    }
}

impl std::fmt::Display for Cap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cap::Mib(mib) => write!(f, "{mib}"),
            Cap::Unlimited => f.write_str("unlimited"),
        }
    }
}

impl Session {
    /// Each flag with its value, where the value is not the default.
    fn moved(&self) -> Vec<(&'static str, String)> {
        let numbers = [
            ("keepalive", self.keepalive, KEEPALIVE),
            ("idle", self.idle, IDLE),
            ("session-hours", self.session_hours, HOURS),
            ("connect", self.connect, CONNECT),
        ];
        let mut out: Vec<(&'static str, String)> = numbers
            .into_iter()
            .filter(|(_, value, default)| value != default)
            .map(|(n, v, _)| (n, v.to_string()))
            .collect();
        if self.max_session_mib != Cap::Mib(MIB) {
            out.push(("max-session-mib", self.max_session_mib.to_string()));
        }
        out
    }

    /// Whether a flag moved a limit: the limits go with the ssh road.
    pub fn given(&self) -> Option<&'static str> {
        self.moved().first().map(|(name, _)| *name)
    }

    /// The words of `serve` that give these flags again: each flag that is
    /// not its default.
    pub fn words(&self, out: &mut Vec<String>) {
        for (name, value) in self.moved() {
            out.extend([format!("--{name}"), value]);
        }
    }

    /// The limits of the road; each other limit is the contract's.
    pub fn limits(&self) -> Limits {
        Limits {
            keepalive: Duration::from_secs(self.keepalive),
            idle: Duration::from_secs(self.idle),
            session: Duration::from_secs(self.session_hours * 3600),
            bytes: self.max_session_mib.bytes(),
            connect: Duration::from_secs(self.connect),
            ..Limits::default()
        }
    }

    /// The limits in the words of the first line, after a comma; none at
    /// the defaults.
    pub fn shown(&self) -> String {
        let moved = self.moved();
        if moved.is_empty() {
            return String::new();
        }
        let each: Vec<String> = moved.iter().map(|(name, value)| format!("--{name} {value}")).collect();
        format!(", the limits of a session {}", each.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Parser)]
    struct Words {
        #[command(flatten)]
        session: Session,
    }

    fn parse(words: &[&str]) -> Result<Session, String> {
        let argv = std::iter::once("serve").chain(words.iter().copied());
        Words::try_parse_from(argv).map(|w| w.session).map_err(|e| e.to_string())
    }

    #[test]
    fn with_no_flag_the_limits_are_the_contract_s_and_no_word_is_given() {
        let session = parse(&[]).unwrap();
        let (got, want) = (session.limits(), Limits::default());
        assert_eq!(
            (got.keepalive, got.idle, got.session, got.bytes, got.connect, got.half_closed),
            (want.keepalive, want.idle, want.session, want.bytes, want.connect, want.half_closed)
        );
        let mut words = Vec::new();
        session.words(&mut words);
        assert!(words.is_empty() && session.shown().is_empty() && session.given().is_none(), "{words:?}");
    }

    #[test]
    fn each_flag_takes_its_unit_and_its_words_parse_to_the_same_limits() {
        let given = ["--keepalive", "7", "--idle", "5", "--session-hours", "24", "--max-session-mib", "512"];
        let session = parse(&[&given[..], &["--connect", "30"]].concat()).unwrap();
        let l = session.limits();
        assert_eq!(
            (l.keepalive, l.idle, l.connect),
            (Duration::from_secs(7), Duration::from_secs(5), Duration::from_secs(30))
        );
        assert_eq!((l.session, l.bytes), (Duration::from_secs(24 * 3600), 512 << 20));
        let mut words = Vec::new();
        session.words(&mut words);
        let again = parse(&words.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        assert_eq!(again.moved(), session.moved());
        assert_eq!(session.given(), Some("keepalive"));
        assert!(
            session.shown().starts_with(", the limits of a session --keepalive 7, --idle 5"),
            "{}",
            session.shown()
        );
    }

    /// Each flag has the bounds of podssh's: two values that it takes and
    /// two that it refuses, and a word that is no whole number.
    #[test]
    fn each_flag_refuses_a_value_out_of_its_bounds() {
        let rows = [
            ("--keepalive", ["1", "3600"], ["0", "3601"]),
            ("--idle", ["1", "86400"], ["0", "86401"]),
            ("--session-hours", ["1", "168"], ["0", "169"]),
            ("--max-session-mib", ["1", "4096"], ["0", "4097"]),
            ("--connect", ["1", "120"], ["0", "121"]),
        ];
        for (flag, good, bad) in rows {
            for value in good {
                assert!(parse(&[flag, value]).is_ok(), "{flag} {value}");
            }
            for value in bad.into_iter().chain(["-1", "1.5", "5s", "x"]) {
                let word = format!("{flag}={value}");
                let refused = parse(&[&word]).err().unwrap_or_else(|| panic!("{word} taken"));
                assert!(refused.contains(flag), "{flag} {value}: {refused}");
            }
        }
    }

    #[test]
    fn the_cap_of_a_session_may_be_unlimited_in_any_case() {
        for word in ["unlimited", "UNLIMITED", " Unlimited "] {
            assert_eq!(word.parse::<Cap>(), Ok(Cap::Unlimited), "{word:?}");
        }
        let session = parse(&["--max-session-mib", "unlimited"]).unwrap();
        assert_eq!(session.limits().bytes, pod_relay::relay::UNLIMITED);
        for word in ["unlimit", "none", "infinite"] {
            assert!(word.parse::<Cap>().is_err(), "{word:?}");
        }
    }
}
