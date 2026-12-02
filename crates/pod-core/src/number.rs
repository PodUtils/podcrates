//! One bounded parser of a number that a flag or a variable takes, with one
//! refusal line (PodUtils/podvm#698).
//!
//! Each number has a [`Rule`]: the name of its flag, what it takes, its
//! [`Kind`] and its inclusive range. [`parse`] reads the text with no sign,
//! no space and no exponent, and gives [`Edge::Bad`] for a text that is not
//! a number of the kind, [`Edge::Low`] under the range and [`Edge::High`]
//! over it (a value past 64 bits, or a product that overflows, included).
//! It never wraps, clamps or panics. [`line()`] gives the one line of each
//! refusal, for example `-t takes whole seconds from 0 to
//! 18446744073709551, not "abc"`, and [`check`] is [`parse`] and [`line()`].
//! The caller keeps its own table of rules and adds its own lead
//! (`TOOL VERB: `) to the line.

/// How the text of a number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Decimal digits only.
    Whole,
    /// Digits, then an optional unit: `b`, or `k`, `m`, `g` or `t` (powers
    /// of 1024) with an optional `i` and `b` after it (`GiB`, `mb`), in any
    /// case. The value is bytes.
    Bytes,
    /// Digits, and a point with digits after it. The value is thousandths;
    /// the digits after the third are cut.
    Milli,
}

/// Why a text is not a value of its rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Not a number of the kind: a sign, a letter, a space, an exponent,
    /// nothing.
    Bad,
    /// A number under the range.
    Low,
    /// A number over the range, or one that does not fit 64 bits.
    High,
}

/// The rule of one number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The flag or the variable, as the line names it.
    pub flag: &'static str,
    /// What the flag takes, after "takes": `a count of processes`.
    pub what: &'static str,
    pub kind: Kind,
    /// The least and the greatest value, in the unit of [`Kind`].
    pub lo: u64,
    pub hi: u64,
    /// What needs `lo`, for the line of a value under it: "the machine
    /// tier needs at least 256 MiB". Empty for no such clause.
    pub least: &'static str,
}

impl Rule {
    /// A rule with no clause for a value under `lo`.
    pub const fn new(flag: &'static str, what: &'static str, kind: Kind, lo: u64, hi: u64) -> Rule {
        Rule { flag, what, kind, lo, hi, least: "" }
    }

    /// This rule, whose line of a value under `lo` says that `who` needs it.
    pub const fn needs(mut self, who: &'static str) -> Rule {
        self.least = who;
        self
    }
}

/// The largest value of a signed 64-bit count: docker's own bound of a size.
pub const I64_MAX: u64 = i64::MAX as u64;
/// The largest count of seconds whose milliseconds fit a `u64`.
pub const SECONDS_MAX: u64 = u64::MAX / 1000;
/// What a rule of [`Kind::Bytes`] takes, for its line.
pub const SIZE: &str = "a size in bytes, with k, m, g or t";

/// The digits of `raw` as a number: `Bad` for each other text, `High` for
/// digits that do not fit 64 bits.
fn digits(raw: &str) -> Result<u64, Edge> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Edge::Bad);
    }
    raw.parse::<u64>().map_err(|_| Edge::High)
}

/// The multiplier of a unit text (`k`, `GiB`, `mb`, `b`, empty), or `None`.
fn unit(text: &str) -> Option<u64> {
    let t = text.to_ascii_lowercase();
    let t = t.strip_suffix('b').unwrap_or(&t);
    let letter = match t.strip_suffix('i') {
        Some(rest) if !rest.is_empty() => rest,
        _ => t,
    };
    match letter {
        "" => Some(1),
        "k" => Some(1 << 10),
        "m" => Some(1 << 20),
        "g" => Some(1 << 30),
        "t" => Some(1 << 40),
        _ => None,
    }
}

/// The value of `raw` in the unit of `kind`, with no range.
pub fn value(kind: Kind, raw: &str) -> Result<u64, Edge> {
    match kind {
        Kind::Whole => digits(raw),
        Kind::Bytes => {
            let cut = raw.find(|c: char| !c.is_ascii_digit()).unwrap_or(raw.len());
            let (number, text) = raw.split_at(cut);
            let n = digits(number)?;
            let mult = unit(text).ok_or(Edge::Bad)?;
            n.checked_mul(mult).ok_or(Edge::High)
        }
        Kind::Milli => {
            let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
            let w = digits(whole)?;
            if (raw.contains('.') && fraction.is_empty()) || !fraction.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Edge::Bad);
            }
            // The first three digits as thousandths: "5" is 500, "05" is 50.
            let milli =
                fraction.bytes().chain(std::iter::repeat(b'0')).take(3).fold(0, |n, b| n * 10 + u64::from(b - b'0'));
            w.checked_mul(1000).and_then(|n| n.checked_add(milli)).ok_or(Edge::High)
        }
    }
}

/// The value of `raw` under `rule`, or why not.
pub fn parse(rule: &Rule, raw: &str) -> Result<u64, Edge> {
    let n = value(rule.kind, raw)?;
    if n < rule.lo {
        Err(Edge::Low)
    } else if n > rule.hi {
        Err(Edge::High)
    } else {
        Ok(n)
    }
}

/// A value as a line writes it: thousandths as a decimal.
pub fn show(kind: Kind, n: u64) -> String {
    match kind {
        Kind::Milli if !n.is_multiple_of(1000) => {
            format!("{}.{:03}", n / 1000, n % 1000).trim_end_matches('0').to_string()
        }
        Kind::Milli => (n / 1000).to_string(),
        _ => n.to_string(),
    }
}

/// The least value of a rule in its clause: a size in the largest binary
/// unit that holds it whole (`256 MiB`).
fn least_value(kind: Kind, n: u64) -> String {
    if kind != Kind::Bytes {
        return show(kind, n);
    }
    let units = [(40, "TiB"), (30, "GiB"), (20, "MiB"), (10, "KiB")];
    match units.iter().find(|(shift, _)| n >= 1 << shift && n.trailing_zeros() >= *shift) {
        Some((shift, name)) => format!("{} {name}", n >> shift),
        None => format!("{n} bytes"),
    }
}

/// The one line of a refused value: the flag, the range and the value. No
/// lead of a tool and no stop; the caller adds its own.
pub fn line(rule: &Rule, raw: &str, why: Edge) -> String {
    let (lo, hi) = (show(rule.kind, rule.lo), show(rule.kind, rule.hi));
    let head = format!("{} takes {} from {lo} to {hi}", rule.flag, rule.what);
    match why {
        Edge::High => format!("{head}, {raw:?} is too large (the bound is {hi})"),
        Edge::Low if !rule.least.is_empty() => {
            format!("{head}, not {raw:?}: {} needs at least {}", rule.least, least_value(rule.kind, rule.lo))
        }
        Edge::Bad | Edge::Low => format!("{head}, not {raw:?}"),
    }
}

/// The value of `raw` under `rule`, or the line that refuses it.
pub fn check(rule: &Rule, raw: &str) -> Result<u64, String> {
    parse(rule, raw).map_err(|why| line(rule, raw, why))
}

#[cfg(test)]
mod tests;
