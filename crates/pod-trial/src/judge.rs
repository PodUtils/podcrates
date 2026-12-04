//! The metrics of a stored stdout, and the judgement of a trial. The runner
//! and the validator use the same functions on the same stored bytes: the
//! validator does not trust a metric or an `ok` of a record.
//!
//! The lines of a stdout that give values:
//!
//! * `metric NAME VALUE`: a metric; VALUE is a decimal number;
//! * `checksum VALUE`: the checksum of the oracle group of the case.
//!
//! Each other line is the program's own text.

use std::collections::BTreeMap;

use crate::manifest::{Manifest, valid_name};
use crate::record::Trial;

/// What a stored stdout gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    /// Each metric with a finite value.
    pub metrics: BTreeMap<String, f64>,
    pub checksum: Option<String>,
    /// Each line that gives a value and cannot be used.
    pub faults: Vec<String>,
}

/// Read the metrics and the checksum of `stdout`.
pub fn parse(stdout: &[u8]) -> Parsed {
    let text = String::from_utf8_lossy(stdout);
    let mut out = Parsed::default();
    let mut seen = std::collections::BTreeSet::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["metric", name, value] => {
                if !valid_name(name) {
                    out.faults.push(format!("the metric name {name:?} is not a name"));
                    continue;
                }
                if !seen.insert(*name) {
                    out.faults.push(format!("the metric {name} is there two times"));
                    continue;
                }
                match value.parse::<f64>() {
                    Ok(v) if v.is_finite() => {
                        out.metrics.insert((*name).to_string(), v);
                    }
                    Ok(_) => out.faults.push(format!("the metric {name} is not finite")),
                    Err(_) => out.faults.push(format!("the metric {name} is not a number")),
                }
            }
            ["metric", ..] => out.faults.push("a metric line is not `metric NAME VALUE`".into()),
            ["checksum", value] if out.checksum.is_none() => out.checksum = Some((*value).to_string()),
            ["checksum", ..] => out.faults.push("the checksum line is not one `checksum VALUE`".into()),
            _ => {}
        }
    }
    out
}

/// Why the trial `t` with its stored output is not ok, else none. The
/// first fault in this order: the setup, the trial command, the byte limit,
/// the cleanup, a leftover process, a failure marker, a metric, the work,
/// the checksum of an oracle group.
pub fn judge(m: &Manifest, t: &Trial, stdout: &[u8], stderr: &[u8]) -> Option<String> {
    if let Some((i, why)) = t.setup.iter().enumerate().find_map(|(i, s)| s.fault().map(|w| (i, w))) {
        return Some(format!("the setup command {} failed: {why}", i + 1));
    }
    let Some(step) = &t.trial else {
        return Some("the trial command did not run".into());
    };
    if let Some(why) = step.fault() {
        return Some(format!("the trial command failed: {why}"));
    }
    if t.stdout.truncated || t.stderr.truncated {
        return Some(format!("the output passed the limit of {} bytes", m.output_limit));
    }
    if let Some((i, why)) = t.cleanup.iter().enumerate().find_map(|(i, s)| s.fault().map(|w| (i, w))) {
        return Some(format!("the cleanup command {} failed: {why}", i + 1));
    }
    if t.leftover > 0 {
        return Some(format!("{} processes stayed after the trial", t.leftover));
    }
    for marker in &m.failure_markers {
        let has = |bytes: &[u8]| bytes.windows(marker.len()).any(|w| w == marker.as_bytes());
        if has(stdout) || has(stderr) {
            return Some(format!("the output holds the failure marker {marker:?}"));
        }
    }
    let parsed = parse(stdout);
    if let Some(fault) = parsed.faults.first() {
        return Some(fault.clone());
    }
    match parsed.metrics.get(&m.work) {
        None => return Some(format!("the work metric {} is not in the output", m.work)),
        Some(v) if *v <= 0.0 => return Some(format!("the work metric {} is {v}: no work", m.work)),
        Some(_) => {}
    }
    let group = m.case(&t.case).and_then(|c| c.oracle.as_deref());
    if let (Some(group), None) = (group, &parsed.checksum) {
        return Some(format!("the case is in the oracle group {group}, and the output gives no checksum"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_a_stdout_give_the_metrics_and_the_checksum() {
        let p = parse(b"hello\nmetric ops 12\nmetric ms 1.5e3\nchecksum ab12\n");
        assert_eq!(p.metrics.get("ops"), Some(&12.0));
        assert_eq!(p.metrics.get("ms"), Some(&1500.0));
        assert_eq!(p.checksum.as_deref(), Some("ab12"));
        assert!(p.faults.is_empty(), "{:?}", p.faults);
    }

    #[test]
    fn a_bad_metric_line_is_a_fault() {
        for (text, word) in [
            ("metric ops nan\n", "not finite"),
            ("metric ops inf\n", "not finite"),
            ("metric ops x\n", "not a number"),
            ("metric ops 1\nmetric ops 2\n", "two times"),
            ("metric a/b 1\n", "not a name"),
            ("metric ops\n", "not `metric"),
            ("checksum a\nchecksum b\n", "checksum"),
        ] {
            let p = parse(text.as_bytes());
            assert!(p.faults.iter().any(|f| f.contains(word)), "{text:?}: {:?}", p.faults);
        }
    }
}
