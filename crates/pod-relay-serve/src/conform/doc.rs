//! The checks of the text of `/llms.txt` and `/llms-full.txt`: the title,
//! the contract version and the close codes. A deployment writes its
//! document by hand: the version stands in a heading or in bold, and a
//! close is a row of a table (`| 1008 | not authorized |`) or a list
//! (`` `1008` not authorized / bad client info; ``).

use std::collections::HashSet;

use pod_relay_core::contract::{Close, iroh, ssh, ts};
use pod_relay_core::middleware::Relay;

/// An index of Markdown: its first line is a title.
pub fn index(text: &str) -> Result<(), String> {
    match text.lines().next() {
        Some(line) if line.starts_with("# ") => Ok(()),
        _ => Err("/llms.txt does not start with a title line".into()),
    }
}

/// The contract version of `relay` in this build. The facts pin the same
/// version for each deployment (`relay-facts.json`, `pin.version`).
pub fn version_of(relay: Relay) -> &'static str {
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

/// Each `(code, reason)` that `text` gives: a row of a table whose first two
/// cells are a code (or two, `1000 or 1011`) and a reason, each code span that
/// is a code and its reason, and each reason of a list after a code in
/// backticks, separated by ` / `, to `;`, `.` or the next backticks.
pub fn listed(text: &str) -> HashSet<(u16, String)> {
    let mut found = HashSet::new();
    for line in text.lines() {
        let mut cells = line.trim().strip_prefix('|').unwrap_or_default().split('|').map(str::trim);
        if let (Some(codes), Some(reason)) = (cells.next(), cells.next()) {
            let codes = codes.split(" or ").filter_map(|code| code.parse::<u16>().ok());
            found.extend(codes.map(|code| (code, reason.to_string())));
        }
    }
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut rest = flat.as_str();
    while let Some(at) = rest.find('`') {
        rest = &rest[at + 1..];
        let Some(close) = rest.find('`') else { break };
        if let Some((code, reason)) = rest[..close].split_once(' ')
            && let Ok(code) = code.parse::<u16>()
        {
            found.insert((code, reason.to_string()));
            rest = &rest[close + 1..];
            continue;
        }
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
pub fn closes<'a>(list: impl IntoIterator<Item = &'a Close>, text: &str) -> Result<(), String> {
    let given = listed(text);
    let missing: Vec<String> = list
        .into_iter()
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
            assert_eq!(versions_in(&full), [version_of(relay)], "{relay:?}");
            if relay != Relay::Iroh {
                let list = if relay == Relay::Ssh { ssh::FORWARD_CLOSES } else { ts::CLOSES };
                assert_eq!(closes(list, &full), Ok(()), "{relay:?}");
                let cut = full.replace("| 1003 |", "| 1002 |");
                assert!(closes(list, &cut).is_err(), "{relay:?}");
            }
        }
    }

    #[test]
    fn a_version_is_a_whole_word_in_a_heading_or_in_bold() {
        // The ssh Worker names its version in headings, the ts Worker in bold.
        assert_eq!(versions_in("## Forward close codes (version 2026-12-20-r1)\n"), ["2026-12-20-r1"]);
        assert_eq!(versions_in("Version **2026-12-08-r8**; region"), ["2026-12-08-r8"]);
        assert!(versions_in("version x2026-12-20-r1").is_empty() && versions_in("measured 2026-12-08").is_empty());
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
        // The rows of the ssh Worker's document: two codes in one row, and a
        // close in the text of the ts Worker's limits.
        let two =
            listed("| 1000 or 1011 | node-supplied | operator | a refusal |\n(`1011 relay backpressure`) x `1013`");
        assert!(two.contains(&(1000, "node-supplied".into())) && two.contains(&(1011, "node-supplied".into())));
        assert!(two.contains(&(1011, "relay backpressure".into())));
        let table = "| Code | Reason | Meaning |\n| --- | --- | --- |\n| 1009 | frame too large | big |\n";
        assert!(listed(table).contains(&(1009, "frame too large".to_string())));
        assert!(!listed("text `ab` 1009 frame too large").contains(&(1009, "frame too large".to_string())));
    }
}
