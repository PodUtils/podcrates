//! The limits of a session of `podrelay serve` that its owner can move, with
//! the names, the units and the bounds of `podssh relay serve`:
//! `--max-session-mib`, `--session-hours`, `--idle`, `--keepalive` and
//! `--connect`. Each default is the contract's: no cap of bytes, 12 h, 180 s,
//! 25 s and 10 s. `--max-session-mib` holds on each road, the reverse road
//! too; the other ones are of the forward road. `/relays.json` publishes what
//! is in force.

use std::sync::Arc;
use std::time::Duration;

use pod_core::number::{self, Kind, Rule};
use pod_relay_core::contract::ssh::NO_BYTE_CAP;
use pod_relay_serve::ssh::{Ssh, reverse};

/// What a flag of seconds takes, for its line.
const SECONDS: &str = "whole seconds";
/// The bounds of `podssh relay serve`.
const MAX_SESSION: Rule = Rule::new("--max-session-mib", "whole MiB", Kind::Whole, 1, 4096);
const SESSION: Rule = Rule::new("--session-hours", "whole hours", Kind::Whole, 1, 168);
const IDLE: Rule = Rule::new("--idle", SECONDS, Kind::Whole, 1, 86_400);
const KEEPALIVE: Rule = Rule::new("--keepalive", SECONDS, Kind::Whole, 1, 3600);
const CONNECT: Rule = Rule::new("--connect", SECONDS, Kind::Whole, 1, 120);
/// The word of `--max-session-mib` for no cap, in any case.
const UNLIMITED: &str = "unlimited";

// The flags of the limits, each as its owner wrote it.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct LimitFlags {
    /// End a session of any road after this many MiB of payload, both ways
    /// together: from 1 to 4096, or unlimited for no cap. The default is
    /// unlimited.
    #[arg(long, value_name = "MIB")]
    pub max_session_mib: Option<String>,
    /// End a session of the forward road after this many hours, from 1 to
    /// 168. The default is 12.
    #[arg(long, value_name = "HOURS")]
    pub session_hours: Option<String>,
    /// End a connection of the forward road after this many seconds with no
    /// payload, from 1 to 86400. The default is 180. The split HTTP
    /// transport waits 60 seconds at most.
    #[arg(long, value_name = "SECONDS")]
    pub idle: Option<String>,
    /// Send each client of the forward road an empty frame at this interval
    /// in seconds, from 1 to 3600. The default is 25.
    #[arg(long, value_name = "SECONDS")]
    pub keepalive: Option<String>,
    /// Wait this many seconds for the dial of a target, from 1 to 120. The
    /// default is 10.
    #[arg(long, value_name = "SECONDS")]
    pub connect: Option<String>,
}

impl LimitFlags {
    /// Each flag that was given, with its value.
    pub fn given(&self) -> Vec<(&'static str, &str)> {
        [
            ("max-session-mib", &self.max_session_mib),
            ("session-hours", &self.session_hours),
            ("idle", &self.idle),
            ("keepalive", &self.keepalive),
            ("connect", &self.connect),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value.as_deref()?)))
        .collect()
    }

    /// Put the limits of the flags on `ssh`, whose pairs have no socket yet.
    /// The words of the first line, after a comma: none when no flag was
    /// given. `Err` is the line of a refused value.
    pub fn put(&self, ssh: &mut Ssh) -> Result<String, String> {
        if let Some(text) = &self.max_session_mib {
            let bytes = session_bytes(text)?;
            ssh.limits.bytes = bytes;
            ssh.pairs = Arc::new(reverse::Pairs::in_memory().with_session_bytes(bytes));
        }
        if let Some(text) = &self.session_hours {
            ssh.limits.session = Duration::from_secs(number::check(&SESSION, text)? * 3600);
        }
        let seconds = [
            (&IDLE, &self.idle, &mut ssh.limits.idle),
            (&KEEPALIVE, &self.keepalive, &mut ssh.limits.keepalive),
            (&CONNECT, &self.connect, &mut ssh.limits.connect),
        ];
        for (rule, text, limit) in seconds {
            if let Some(text) = text {
                *limit = Duration::from_secs(number::check(rule, text)?);
            }
        }
        let words: Vec<String> = self.given().iter().map(|(name, value)| format!("--{name} {value}")).collect();
        Ok(if words.is_empty() { String::new() } else { format!(", with {}", words.join(" ")) })
    }
}

/// `--max-session-mib`: the bytes of a session, both ways together, or the
/// contract's no cap.
fn session_bytes(text: &str) -> Result<u64, String> {
    if text.eq_ignore_ascii_case(UNLIMITED) {
        return Ok(NO_BYTE_CAP);
    }
    let mib = number::check(&MAX_SESSION, text).map_err(|line| format!("{line}, or {UNLIMITED} for no cap"))?;
    Ok(mib << 20)
}

#[cfg(test)]
mod tests {
    use pod_relay_core::ssh::pairs::Role;

    use super::*;

    fn road() -> Ssh {
        Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).expect("random bytes")
    }

    fn flags(put: impl FnOnce(&mut LimitFlags)) -> LimitFlags {
        let mut flags = LimitFlags::default();
        put(&mut flags);
        flags
    }

    /// With no flag, a session has no cap of bytes on each road, and the
    /// contract's times.
    #[test]
    fn with_no_flag_a_session_has_no_cap_of_bytes() {
        let mut ssh = road();
        assert_eq!(LimitFlags::default().put(&mut ssh), Ok(String::new()));
        assert_eq!((ssh.limits.bytes, ssh.pairs.session_bytes()), (NO_BYTE_CAP, NO_BYTE_CAP));
        let l = &ssh.limits;
        let times = [l.session, l.idle, l.keepalive, l.connect].map(|time| time.as_secs());
        assert_eq!(times, [12 * 3600, 180, 25, 10]);
    }

    /// The flag caps each road, and each pair that the road makes.
    #[test]
    fn max_session_mib_caps_each_road() {
        let now = pod_relay_serve::ssh::now_ms();
        for (text, bytes) in [("1", 1 << 20), ("64", 64 << 20), ("4096", 4096 << 20), ("Unlimited", NO_BYTE_CAP)] {
            let mut ssh = road();
            let words = flags(|f| f.max_session_mib = Some(text.into())).put(&mut ssh);
            assert_eq!(words, Ok(format!(", with --max-session-mib {text}")));
            assert_eq!((ssh.limits.bytes, ssh.pairs.session_bytes()), (bytes, bytes), "{text}");
            let made = ssh.pairs.make(now).expect("a pair");
            let pair = ssh.pairs.find(&made.name, Role::Connect, Some(&made.connect), now).expect("the pair");
            assert_eq!(pair.session_bytes, bytes, "a pair of a relay with {text}");
        }
    }

    #[test]
    fn each_time_takes_its_unit() {
        let mut ssh = road();
        let given = LimitFlags {
            session_hours: Some("24".into()),
            idle: Some("5".into()),
            keepalive: Some("7".into()),
            connect: Some("30".into()),
            ..LimitFlags::default()
        };
        let words = ", with --session-hours 24 --idle 5 --keepalive 7 --connect 30";
        assert_eq!(given.put(&mut ssh).as_deref(), Ok(words));
        let l = &ssh.limits;
        let times = [l.session, l.idle, l.keepalive, l.connect].map(|time| time.as_secs());
        assert_eq!(times, [24 * 3600, 5, 7, 30]);
        assert_eq!(l.bytes, NO_BYTE_CAP, "a time sets no cap of bytes");
    }

    /// A flag, how a test gives it, the least and the largest value that it
    /// takes, and the two past them.
    type Case = (&'static str, fn(&mut LimitFlags, String), [&'static str; 2], [&'static str; 2]);

    #[test]
    fn each_flag_has_its_bounds_and_refuses_each_other_text() {
        let cases: [Case; 5] = [
            ("--max-session-mib", |f, v| f.max_session_mib = Some(v), ["1", "4096"], ["0", "4097"]),
            ("--session-hours", |f, v| f.session_hours = Some(v), ["1", "168"], ["0", "169"]),
            ("--idle", |f, v| f.idle = Some(v), ["1", "86400"], ["0", "86401"]),
            ("--keepalive", |f, v| f.keepalive = Some(v), ["1", "3600"], ["0", "3601"]),
            ("--connect", |f, v| f.connect = Some(v), ["1", "120"], ["0", "121"]),
        ];
        for (flag, set, good, bad) in cases {
            for value in good {
                assert!(flags(|f| set(f, value.into())).put(&mut road()).is_ok(), "{flag} {value}");
            }
            for value in bad.into_iter().chain(["-1", "1.5", "5s", "", "none"]) {
                let line = flags(|f| set(f, value.into())).put(&mut road()).expect_err(value);
                assert!(line.starts_with(&format!("{flag} takes whole ")), "{line}");
                assert!(line.contains(&format!("{value:?}")), "{line}");
                assert_eq!(line.ends_with(", or unlimited for no cap"), flag == "--max-session-mib", "{line}");
            }
        }
    }
}
