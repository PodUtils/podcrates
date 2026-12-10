//! The checks of the text of `/llms.txt` and `/llms-full.txt`: the title,
//! the contract version and the close codes. A deployment writes its
//! document by hand: the version stands in a heading or in bold, and a
//! close is a row of a table (`| 1008 | not authorized |`) or a list
//! (`` `1008` not authorized / bad client info; ``).

use std::collections::HashSet;

use pod_relay_core::contract::{Close, ssh, ts};
use pod_relay_core::middleware::Relay;

/// An index of Markdown: its first line is a title.
pub fn index(text: &str) -> Result<(), String> {
    match text.lines().next() {
        Some(line) if line.starts_with("# ") => Ok(()),
        _ => Err("/llms.txt does not start with a title line".into()),
    }
}

pub use pod_relay_core::middleware::fresh::{known_version as version_of, versions_in};

/// The document names the contract version of this build, as a word.
pub fn version(relay: Relay, text: &str) -> Result<(), String> {
    let want = version_of(relay);
    let named = versions_in(text);
    if named.contains(&want) {
        return Ok(());
    }
    match named.as_slice() {
        [] => Err(format!("/llms-full.txt names no contract version; this build has {want}")),
        some => Err(format!("/llms-full.txt names the contract version {}, not {want} of this build", some.join(", "))),
    }
}

/// The closes of the contract of `relay`, where it has a table.
pub fn closes_of(relay: Relay) -> Option<&'static [Close]> {
    match relay {
        Relay::Ssh => Some(ssh::FORWARD_CLOSES),
        Relay::Ts => Some(ts::CLOSES),
        Relay::Iroh => None,
    }
}

/// Each `(code, reason)` that `text` gives: a row of a table whose first two
/// cells are a code and a reason, and each reason of a list after a code in
/// backticks, separated by ` / `, to `;`, `.` or the next backticks.
pub fn listed(text: &str) -> HashSet<(u16, String)> {
    let mut found = HashSet::new();
    for line in text.lines() {
        let mut cells = line.trim().strip_prefix('|').unwrap_or_default().split('|').map(str::trim);
        if let (Some(code), Some(reason)) = (cells.next(), cells.next())
            && let Ok(code) = code.parse::<u16>()
        {
            found.insert((code, reason.to_string()));
        }
    }
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut rest = flat.as_str();
    while let Some(at) = rest.find('`') {
        rest = &rest[at + 1..];
        let Some(close) = rest.find('`') else { break };
        let Ok(code) = rest[..close].parse::<u16>() else { continue };
        rest = &rest[close + 1..];
        let end = rest.find([';', '.', '`']).unwrap_or(rest.len());
        for reason in rest[..end].split(" / ").map(str::trim).filter(|r| !r.is_empty()) {
            found.insert((code, reason.to_string()));
        }
    }
    found
}

/// Each close of `list` is in the document, as `listed` reads it.
pub fn closes(list: &[Close], text: &str) -> Result<(), String> {
    let given = listed(text);
    let missing: Vec<String> = list
        .iter()
        .filter(|c| !given.contains(&(c.code, c.reason.to_string())))
        .map(|c| format!("{} {}", c.code, c.reason))
        .collect();
    match missing.first() {
        None => Ok(()),
        Some(first) => Err(format!(
            "{} close code(s) of the contract are in no table and no list of /llms-full.txt, the first: {first}",
            missing.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_of_the_model_has_the_version_and_each_close() {
        let all = pod_relay_core::contract::facts::own();
        for relay in Relay::ALL {
            let site = pod_relay_core::docs::site_on(&all, Some("a.test"), &[relay]).unwrap();
            let live = pod_relay_core::docs::Live::default();
            let full = pod_relay_core::docs::files(&site, &live).full;
            assert_eq!(version(relay, &full), Ok(()), "{relay:?}");
            if let Some(list) = closes_of(relay) {
                assert_eq!(closes(list, &full), Ok(()), "{relay:?}");
                let cut = full.replace("| 1003 |", "| 1002 |");
                assert!(closes(list, &cut).is_err(), "{relay:?}");
            }
            assert!(version(relay, &full.replace(version_of(relay), "0")).is_err());
        }
    }

    #[test]
    fn a_version_is_a_whole_word_in_a_heading_or_in_bold() {
        // The ssh Worker names its version in headings, the ts Worker in bold.
        let heading = "## Forward close codes (version 2026-12-08-r8)\n";
        assert_eq!(version(Relay::Ssh, heading), Ok(()));
        assert_eq!(version(Relay::Ts, &format!("Version **{}**; region", ts::VERSION)), Ok(()));
        assert!(version(Relay::Ssh, "version 2026-12-08-r80").is_err());
        assert!(version(Relay::Ssh, "version x2026-12-08-r8").is_err());
        let old = "serving the contract of version 2026-10-03-r2.\n## Reverse (version 2026-10-03-r2)";
        let words = version(Relay::Ssh, old).unwrap_err();
        assert!(words.contains("names the contract version 2026-10-03-r2, not 2026-12-08-r8"), "{words}");
        assert!(version(Relay::Iroh, "no version").unwrap_err().contains("names no contract version"));
        assert_eq!(versions_in("a 2026-12-08-r6 b 2026-12-08-r6 2026-1-08-r6"), vec!["2026-12-08-r6"]);
    }

    #[test]
    fn a_close_is_a_row_of_a_table_or_an_item_of_a_list() {
        // The words of the ts Worker's document.
        let list = "5. Close codes: `1008` not authorized / bad client info / duplicate login / mesh\n   \
                    not supported; `1009` frame too large; `1003` binary frames only.\n\n## Limits\n";
        assert_eq!(closes(ts::CLOSES, list), Ok(()));
        let words = closes(ts::CLOSES, &list.replace("duplicate login / ", "")).unwrap_err();
        assert!(words.starts_with("1 close code(s)") && words.ends_with("1008 duplicate login"), "{words}");
        let table = "| Code | Reason | Meaning |\n| --- | --- | --- |\n| 1009 | frame too large | big |\n";
        assert!(listed(table).contains(&(1009, "frame too large".to_string())));
        assert!(!listed("text `ab` 1009 frame too large").contains(&(1009, "frame too large".to_string())));
    }
}
