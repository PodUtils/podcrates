//! The sessions of the resumable layer of `podrelay serve`, by its flags:
//! `--resume-deadline TIME`, how long the road keeps a session whose link is
//! lost; `--resume-budget MIB`, the replay buffers that its sessions hold in
//! all, which bounds how many it keeps; and `--resume-host HOST[:PORT]`, the
//! name of this process in its offer, where several processes share one
//! name and a resume must reach the one that holds its session.

use pod_core::number::{self, Kind, Rule, SPAN};
use pod_relay::relay::parse_relay;
use pod_relay_core::ssh::layer::BUDGET;
use pod_relay_serve::ssh::Resumes;
use pod_session::deadline::{LONGEST, span};
use pod_session::{Settings, replay};

/// The largest `--resume-budget`, in MiB: 16 GiB, 4096 sessions of the
/// default buffer.
const MOST_MIB: u64 = 16 << 10;
/// The rule of `--resume-deadline`: from 1 minute to 72 h, the longest life
/// of a pair.
const DEADLINE: Rule = Rule::new("--resume-deadline", SPAN, Kind::Span, 60, LONGEST.as_secs());

/// The sessions of the flags, and their words for the first line, after a
/// comma; none when no flag of them was given.
pub fn of(deadline: Option<&str>, budget: Option<&str>, host: Option<&str>) -> Result<(Resumes, String), String> {
    let mut settings = Settings::default();
    if let Some(text) = deadline {
        settings.resume_deadline = std::time::Duration::from_secs(number::check(&DEADLINE, text)?);
    }
    let budget_bytes = match budget {
        Some(text) => budget_of(text)?,
        None => BUDGET,
    };
    let mut resumes = Resumes::new(settings, budget_bytes);
    if let Some(text) = host {
        let name = parse_relay(text).map_err(|why| {
            format!("--resume-host: {why}; HOST[:PORT], a name of this process alone in its certificate")
        })?;
        resumes = resumes.named(name);
    }
    let given = deadline.is_some() || budget.is_some() || host.is_some();
    let words = if given { words(&resumes) } else { String::new() };
    Ok((resumes, words))
}

/// `--resume-budget MIB`: 0 keeps no session, and serves none; else from
/// one session's buffer to [`MOST_MIB`].
fn budget_of(text: &str) -> Result<usize, String> {
    let least = (replay::DEFAULT_CAPACITY >> 20) as u64;
    let what = "the MiB of replay buffers of the resumable sessions in all";
    let rule = Rule::new("--resume-budget", what, Kind::Whole, least, MOST_MIB);
    match text.trim() {
        "0" => Ok(0),
        text => {
            number::check(&rule, text).map(|mib| (mib as usize) << 20).map_err(|line| format!("{line}, or 0 for none"))
        }
    }
}

/// The sessions in the words of the first line.
fn words(resumes: &Resumes) -> String {
    let (budget, each) = (resumes.budget(), replay::DEFAULT_CAPACITY);
    if budget < each {
        return ", no resumable session (--resume-budget 0)".to_string();
    }
    let name = resumes.name().map(|n| format!(", each link to {}", pod_relay::token::relay_name(n)));
    let n = budget / each;
    format!(
        ", resumable sessions within {} MiB of replay buffers ({n} session{} of 4 MiB), each kept {} after a loss{}",
        budget >> 20,
        if n == 1 { "" } else { "s" },
        span(resumes.deadline()),
        name.unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_flag_the_sessions_are_the_default_and_the_line_says_nothing() {
        let (resumes, words) = of(None, None, None).unwrap();
        let default = Settings::default().resume_deadline;
        assert_eq!((resumes.budget(), resumes.deadline(), resumes.name()), (BUDGET, default, None));
        assert_eq!(words, "");
    }

    #[test]
    fn the_flags_set_the_budget_the_deadline_and_the_name_and_the_line_says_them() {
        let (resumes, words) = of(Some("30m"), Some("64"), Some("relay-2.relay.example.org:8443")).unwrap();
        assert_eq!((resumes.budget(), resumes.deadline().as_secs()), (64 << 20, 1800));
        let name = resumes.name().cloned().unwrap();
        assert_eq!((name.host.as_str(), name.port), ("relay-2.relay.example.org", 8443));
        assert_eq!(
            words,
            ", resumable sessions within 64 MiB of replay buffers (16 sessions of 4 MiB), each kept 30 min after a \
             loss, each link to relay-2.relay.example.org:8443"
        );
        let (none, words) = of(None, Some("0"), None).unwrap();
        assert_eq!((none.budget(), words.as_str()), (0, ", no resumable session (--resume-budget 0)"));
        assert_eq!(none.offer()["layer"], false, "a budget of none offers no road");
    }

    #[test]
    fn a_flag_out_of_its_bounds_is_refused_with_its_words() {
        for (deadline, budget, host, says) in [
            (Some("30s"), None, None, "--resume-deadline takes a span of time, with s, m, h or d from 1m to 3d"),
            (Some("10x"), None, None, "not \"10x\""),
            (None, Some("3"), None, "from 4 to 16384, not \"3\", or 0 for none"),
            (None, Some("16385"), None, "is too large (the bound is 16384), or 0 for none"),
            (None, Some("lots"), None, "--resume-budget takes"),
            (None, None, Some("a/b"), "--resume-host"),
            (None, None, Some("relay.example.org:0"), "--resume-host"),
        ] {
            let refusal = of(deadline, budget, host).err().unwrap_or_else(|| panic!("taken: {deadline:?} {budget:?}"));
            assert!(refusal.contains(says), "{deadline:?} {budget:?} {host:?}: {refusal}");
        }
    }
}
