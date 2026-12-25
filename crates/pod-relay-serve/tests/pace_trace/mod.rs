//! What the window that follows the path does in a process of the measure:
//! each step of `pod_session::pace` as a line of that process, and the lines
//! of one run as text.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Instant;

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// The mark of a line of a step.
pub const MARK: &str = "@pace ";
/// The window is shown each so many milliseconds.
const EACH: u64 = 100;

/// One step: which link, why, and the numbers after it.
#[derive(Default)]
struct Step {
    why: String,
    /// The link, the window in KiB, the round trip and the base in ms, the
    /// rate in KB/s, and the KiB in flight at the question.
    numbers: [u64; 6],
}

const NAMES: [&str; 6] = ["link", "window", "took", "base", "rate", "flight"];

impl Visit for Step {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if let Some(at) = NAMES.iter().position(|name| *name == field.name()) {
            self.numbers[at] = value;
        }
    }

    fn record_str(&mut self, _: &Field, value: &str) {
        self.why = value.to_string();
    }

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

struct Steps(Instant);

impl Subscriber for Steps {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == pod_session::pace::TRACE
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut step = Step::default();
        event.record(&mut step);
        let numbers = step.numbers.map(|number| number.to_string()).join("|");
        println!("{MARK}{}|{}|{numbers}", self.0.elapsed().as_millis(), step.why);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// Say each step of this process from now on.
pub fn listen() {
    let _ = tracing::subscriber::set_global_default(Steps(Instant::now()));
}

/// A line of [`Steps`], without its mark: when, why, and the numbers.
fn read(line: &str) -> Option<(u64, &str, [u64; 6])> {
    let mut parts = line.trim().split('|');
    let (at, why) = (parts.next()?.parse().ok()?, parts.next()?);
    let mut numbers = [0; 6];
    for number in &mut numbers {
        *number = parts.next()?.parse().ok()?;
    }
    Some((at, why, numbers))
}

/// The steps of one run: the count of each reason over all its links, and the
/// window each 100 ms. With `one` stream, each step of all its links, one after
/// the other; else the window is that of the first link.
pub fn told(lines: &[String], one: bool) -> String {
    let steps: Vec<_> = lines.iter().filter_map(|line| read(line)).collect();
    let Some(&(start, _, [link, ..])) = steps.first() else { return "no step\n".into() };
    let mut reasons = BTreeMap::new();
    for (_, why, _) in &steps {
        *reasons.entry(*why).or_insert(0) += 1;
    }
    let mut out = format!("  reasons: {reasons:?}\n  window in MiB each {EACH} ms:");
    let first: Vec<_> = steps.iter().filter(|(_, _, numbers)| one || numbers[0] == link).collect();
    let end = first.last().map_or(start, |(at, ..)| *at);
    for at in (start..=end).step_by(EACH as usize) {
        let now = first.iter().rev().find(|(then, ..)| *then <= at);
        let _ = write!(out, " {:.1}", now.map_or(0.0, |(_, _, numbers)| numbers[1] as f64 / 1024.0));
    }
    out.push('\n');
    if one {
        out.push_str("  ms | why | window KiB | round trip | base | KB/s | in flight KiB\n");
        for (at, why, [_, window, took, base, rate, flight]) in first {
            let _ = writeln!(out, "  {} | {why} | {window} | {took} | {base} | {rate} | {flight}", at - start);
        }
    }
    out
}
