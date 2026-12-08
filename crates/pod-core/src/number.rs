//! One bounded parser of a number that a flag or a variable takes, with one
//! refusal line (PodUtils/podvm#698).
//!
//! Each number has a [`Rule`]: the name of its flag, what it takes, its
//! [`Kind`] and its inclusive range. [`parse`] reads the text with no sign,
//! no space and no exponent, and gives [`Edge::Bad`] for a text that is not
//! a number of the kind, [`Edge::Low`] under the range and [`Edge::High`]
//! over it (a value past 64 bits, or a product that overflows, included),
//! and [`Edge::Grain`] for a size that is not whole in the granule of its
//! kind ([`Kind::Grained`]: `0.5G` is 512 MiB, `1.9M` is not whole MiB).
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
    /// A size as [`Kind::Bytes`] that can have a fraction (`0.5G`, `1.5g`),
    /// at most 19 digits after the point. The value is bytes, and it must be
    /// a whole count of the granule in the field (`1 << 20`: `1.9M` is
    /// refused, not cut). A granule of 0 is 1.
    Grained(u64),
    /// Digits and one unit of `s`, `m`, `h` or `d`, in lower case. The value
    /// is seconds. A text with no unit or with a fraction is refused.
    Span,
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
    /// A size of [`Kind::Grained`] that is not a whole count of its granule.
    Grain,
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
/// What a rule of [`Kind::Grained`] takes, for its line.
pub const SIZE_FRACTION: &str = "a size in bytes, with k, m, g or t and an optional fraction";
/// What a rule of [`Kind::Span`] takes, for its line.
pub const SPAN: &str = "a span of time, with s, m, h or d";
/// The units of [`Kind::Span`] in seconds, largest first.
const SPAN_UNITS: [(char, u64); 4] = [('d', 86_400), ('h', 3_600), ('m', 60), ('s', 1)];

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

/// The bytes of a size with an optional fraction (`0.5G`), exact, or why
/// not: `Grain` for a value that is not a whole count of `granule` bytes.
fn grained(raw: &str, granule: u64) -> Result<u64, Edge> {
    let cut = raw.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(raw.len());
    let (number, text) = raw.split_at(cut);
    let mult = unit(text).ok_or(Edge::Bad)?;
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let w = digits(whole)?;
    if number.contains('.') && (fraction.is_empty() || fraction.contains('.')) {
        return Err(Edge::Bad);
    }
    let fraction = fraction.trim_end_matches('0');
    // 10^19 still fits a u64; a longer fraction is not a size that a user writes.
    if fraction.len() > 19 {
        return Err(Edge::Bad);
    }
    let part = if fraction.is_empty() { 0 } else { digits(fraction)? };
    let scale = 10u128.pow(fraction.len() as u32);
    let part_bytes = u128::from(part) * u128::from(mult);
    if part_bytes % scale != 0 {
        return Err(Edge::Grain);
    }
    let bytes = w
        .checked_mul(mult)
        .and_then(|n| u64::try_from(part_bytes / scale).ok().and_then(|p| n.checked_add(p)))
        .ok_or(Edge::High)?;
    if bytes.is_multiple_of(granule.max(1)) { Ok(bytes) } else { Err(Edge::Grain) }
}

/// The seconds of a span (`30m`): digits and one unit.
fn span(raw: &str) -> Result<u64, Edge> {
    let mut chars = raw.chars();
    let last = chars.next_back().ok_or(Edge::Bad)?;
    let (_, secs) = SPAN_UNITS.iter().find(|(c, _)| *c == last).ok_or(Edge::Bad)?;
    digits(chars.as_str())?.checked_mul(*secs).ok_or(Edge::High)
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
        Kind::Grained(granule) => grained(raw, granule),
        Kind::Span => span(raw),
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

/// A value as a line writes it: thousandths as a decimal, and a span in
/// the largest unit that holds it whole (`30m`).
pub fn show(kind: Kind, n: u64) -> String {
    match kind {
        Kind::Span => {
            let (c, secs) = SPAN_UNITS.iter().find(|(_, secs)| n > 0 && n.is_multiple_of(*secs)).unwrap_or(&('s', 1));
            format!("{}{c}", n / secs)
        }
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
    if !matches!(kind, Kind::Bytes | Kind::Grained(_)) {
        return show(kind, n);
    }
    let units = [(40, "TiB"), (30, "GiB"), (20, "MiB"), (10, "KiB")];
    match units.iter().find(|(shift, _)| n >= 1 << shift && n.trailing_zeros() >= *shift) {
        Some((shift, name)) => format!("{} {name}", n >> shift),
        None if n == 1 => "1 byte".to_string(),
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
        Edge::Grain => {
            let granule = match rule.kind {
                Kind::Grained(g) => g.max(1),
                _ => 1,
            };
            format!("{head}, not {raw:?}: the size is not a whole number of {}", least_value(rule.kind, granule))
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
