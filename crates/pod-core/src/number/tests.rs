//! The table of the rules: for each rule, a value below the range, at each
//! edge, inside, above, past 64 bits, and a text that is not a number.

use super::*;

/// The rules of the table: each kind, a range from 0, a range to
/// `u64::MAX`, and a rule with a clause for a value under its range.
static RULES: &[Rule] = &[
    Rule::new("-t", "whole seconds", Kind::Whole, 0, SECONDS_MAX),
    Rule::new("--timeout", "whole seconds", Kind::Whole, 1, SECONDS_MAX),
    Rule::new("--pids-limit", "a count of processes", Kind::Whole, 1, 4_194_304),
    Rule::new("--tail", "a count of lines", Kind::Whole, 0, u64::MAX),
    Rule::new("--port", "a port", Kind::Whole, 1, 65535),
    Rule::new("--cpus", "a number of CPUs", Kind::Milli, 10, 1_024_000),
    Rule::new("--memory", SIZE, Kind::Bytes, 6 << 20, I64_MAX),
    Rule::new("--tmpfs size", SIZE, Kind::Bytes, 0, I64_MAX),
    Rule::new("--mem", SIZE, Kind::Bytes, 256 << 20, I64_MAX).needs("the machine tier"),
    Rule::new("--memory", SIZE_FRACTION, Kind::Grained(MIB), 64 << 20, 1 << 40),
    Rule::new("--ttl", SPAN, Kind::Span, 60, 30 * 86_400),
];

const MIB: u64 = 1 << 20;

/// The texts that are values of `r`, and the texts that are not.
fn values(r: &Rule) -> (Vec<String>, Vec<String>) {
    let spell = |n: u64| show(r.kind, n);
    let mid = match r.kind {
        Kind::Grained(g) => (r.lo + (r.hi - r.lo) / 2) / g * g,
        _ => r.lo + (r.hi - r.lo) / 2,
    };
    let mut inside = vec![spell(r.lo), spell(r.hi), spell(mid)];
    let mut outside: Vec<String> = Vec::new();
    if r.lo > 0 {
        outside.push(match r.kind {
            Kind::Milli => format!("0.{:03}", r.lo - 1),
            Kind::Span => format!("{}s", r.lo - 1),
            _ => (r.lo - 1).to_string(),
        });
    }
    if r.hi < u64::MAX {
        outside.push(match r.kind {
            Kind::Milli => format!("{}.001", r.hi / 1000),
            Kind::Span => format!("{}s", r.hi + 1),
            _ => (r.hi + 1).to_string(),
        });
    }
    outside.extend(["99999999999999999999999", "18446744073709551616"].map(String::from));
    if matches!(r.kind, Kind::Bytes | Kind::Grained(_)) {
        outside.extend(["99999999999999999999g", "17179869184g", "1x", "g", "1ib", "1kk"].map(String::from));
    }
    let bad = [
        "abc",
        "-1",
        "+1",
        " 1",
        "1 ",
        "",
        "1e3",
        "0x10",
        "1_000",
        "\u{661}\u{662}",
        "NaN",
        "inf",
        "-0",
        "1/2",
        "--1",
        "1,5",
        "1.2.3",
    ];
    outside.extend(bad.map(String::from));
    outside.push(if r.kind == Kind::Milli { "1." } else { "1.5" }.to_string());
    outside.extend(["1.g", ".5g", "1..5g", "1.5.g", "30ms", "1.5h", "s"].map(String::from));
    if !matches!(r.kind, Kind::Bytes | Kind::Grained(_)) {
        outside.push("30M".to_string());
    }
    inside.retain(|t| parse(r, t).is_ok());
    (inside, outside)
}

#[test]
fn each_rule_refuses_each_value_outside_with_one_line() {
    for r in RULES {
        let (lo, hi) = (show(r.kind, r.lo), show(r.kind, r.hi));
        assert_eq!(parse(r, &lo), Ok(r.lo), "{}: lo", r.flag);
        assert_eq!(parse(r, &hi), Ok(r.hi), "{}: hi", r.flag);
        let (inside, outside) = values(r);
        assert_eq!(inside.len(), 3, "{}: {inside:?}", r.flag);
        for t in &inside {
            assert!(check(r, t).is_ok(), "{} {t:?}", r.flag);
        }
        for t in &outside {
            let why = parse(r, t).unwrap_err();
            let line = check(r, t).unwrap_err();
            for part in [r.flag, r.what, &lo, &hi, &format!("{t:?}")] {
                assert!(line.contains(part), "{} {t:?}: {line:?} lacks {part:?}", r.flag);
            }
            assert!(!line.contains('\n'), "{line:?}");
            assert_eq!(line.contains("too large"), why == Edge::High, "{} {t:?}: {line:?}", r.flag);
            assert_eq!(line.contains(" needs at least "), why == Edge::Low && !r.least.is_empty(), "{line:?}");
        }
    }
}

#[test]
fn each_edge_of_a_rule() {
    let mem = &RULES[8];
    assert_eq!(parse(mem, "255m"), Err(Edge::Low));
    assert_eq!(parse(mem, "256m"), Ok(256 << 20));
    assert_eq!(parse(mem, "8388608t"), Err(Edge::High));
    assert_eq!(parse(mem, "17179869184g"), Err(Edge::High), "a product past 64 bits");
    assert_eq!(parse(mem, "1kk"), Err(Edge::Bad));
    assert_eq!(parse(&RULES[3], "18446744073709551615"), Ok(u64::MAX));
    assert_eq!(parse(&RULES[3], "18446744073709551616"), Err(Edge::High));
    assert_eq!(parse(&RULES[0], "-1"), Err(Edge::Bad));
    assert_eq!(parse(&RULES[5], "0.009"), Err(Edge::Low));
    assert_eq!(parse(&RULES[5], "1024.001"), Err(Edge::High));
}

#[test]
fn the_value_is_the_number_in_the_unit_of_its_rule() {
    let (cpus, memory, tmpfs) = (&RULES[5], &RULES[6], &RULES[7]);
    for (rule, text, want) in [
        (&RULES[1], "30", 30u64),
        (memory, "512m", 512 << 20),
        (memory, "1GiB", 1 << 30),
        (memory, "1gb", 1 << 30),
        (memory, "6291456", 6 << 20),
        (memory, "1T", 1 << 40),
        (tmpfs, "0", 0),
        (tmpfs, "100b", 100),
        (cpus, "1.5", 1500),
        (cpus, "0.5", 500),
        (cpus, "0.05", 50),
        (cpus, "0.333333", 333),
        (cpus, "0.01", 10),
        (cpus, "2", 2000),
        (cpus, "1024", 1_024_000),
        (&RULES[0], "0", 0),
    ] {
        assert_eq!(parse(rule, text), Ok(want), "{} {text}", rule.flag);
    }
    assert_eq!(value(Kind::Bytes, "1Ki"), Ok(1024));
    assert_eq!(show(Kind::Milli, 10), "0.01");
    assert_eq!(show(Kind::Milli, 1500), "1.5");
    assert_eq!(show(Kind::Milli, 1_024_000), "1024");
}

/// The lines of the issue, as a consumer reads them.
#[test]
fn the_lines_of_each_edge() {
    assert_eq!(check(&RULES[0], "abc"), Err(r#"-t takes whole seconds from 0 to 18446744073709551, not "abc""#.into()));
    assert_eq!(
        check(&RULES[4], "65536"),
        Err(r#"--port takes a port from 1 to 65535, "65536" is too large (the bound is 65535)"#.into())
    );
    assert_eq!(check(&RULES[4], "0"), Err(r#"--port takes a port from 1 to 65535, not "0""#.into()));
    assert_eq!(
        check(&RULES[8], "64m"),
        Err(format!(
            r#"--mem takes {SIZE} from 268435456 to 9223372036854775807, not "64m": the machine tier needs at least 256 MiB"#
        ))
    );
    assert_eq!(
        check(&RULES[5], "0.001"),
        Err(r#"--cpus takes a number of CPUs from 0.01 to 1024, not "0.001""#.into())
    );
    let odd = Rule::new("--x", SIZE, Kind::Bytes, 1000, 2000).needs("the x");
    assert!(check(&odd, "1").unwrap_err().ends_with("the x needs at least 1000 bytes"));
    let whole = Rule::new("--n", "a count", Kind::Whole, 5, 9).needs("the n");
    assert!(check(&whole, "1").unwrap_err().ends_with("the n needs at least 5"));
}

#[test]
fn a_size_with_a_fraction_is_whole_in_its_granule() {
    let memory = &RULES[9];
    for (text, want) in [
        ("0.5G", 512 * MIB),
        ("1.5g", 1536 * MIB),
        ("1.25GiB", 1280 * MIB),
        ("0.0625g", 64 * MIB),
        ("64m", 64 * MIB),
        ("64.000M", 64 * MIB),
        ("1T", 1 << 40),
        ("67108864", 64 * MIB),
    ] {
        assert_eq!(parse(memory, text), Ok(want), "{text}");
    }
    for text in ["1.9M", "100.5m", "1.3K", "0.3g", "67108865"] {
        assert_eq!(parse(memory, text), Err(Edge::Grain), "{text}");
    }
    assert_eq!(parse(memory, "0.5m"), Err(Edge::Grain));
    assert_eq!(parse(memory, "32m"), Err(Edge::Low));
    assert_eq!(parse(memory, "1.5t"), Err(Edge::High));
    assert_eq!(parse(memory, "1.00000000000000000001g"), Err(Edge::Bad), "a fraction past 19 digits");
    assert_eq!(value(Kind::Grained(1), "1.5k"), Ok(1536));
    assert_eq!(value(Kind::Grained(1), "1.3k"), Err(Edge::Grain), "1.3 KiB is not whole bytes");
    assert_eq!(value(Kind::Grained(0), "0.5"), Err(Edge::Grain), "a granule of 0 is 1");
    assert_eq!(value(Kind::Grained(1), "16777216.5t"), Err(Edge::High));
    assert_eq!(
        check(memory, "1.9M"),
        Err(format!(
            r#"--memory takes {SIZE_FRACTION} from 67108864 to 1099511627776, not "1.9M": the size is not a whole number of 1 MiB"#
        ))
    );
    let bytes = Rule::new("--b", SIZE_FRACTION, Kind::Grained(1), 0, 10);
    assert!(check(&bytes, "0.5").unwrap_err().ends_with("not a whole number of 1 byte"));
}

#[test]
fn a_span_takes_one_unit_and_gives_seconds() {
    let ttl = &RULES[10];
    for (text, want) in [("30m", 1800u64), ("8h", 28_800), ("2d", 172_800), ("90s", 90), ("1m", 60)] {
        assert_eq!(parse(ttl, text), Ok(want), "{text}");
    }
    for text in ["30", "30M", "1.5h", "h", "30 m", "1h30m", "-1h", "1w", "30mm"] {
        assert_eq!(parse(ttl, text), Err(Edge::Bad), "{text}");
    }
    assert_eq!(value(Kind::Span, "0s"), Ok(0));
    assert_eq!(value(Kind::Span, "213503982334602d"), Err(Edge::High), "a product past 64 bits");
    assert_eq!(parse(ttl, "59s"), Err(Edge::Low));
    assert_eq!(parse(ttl, "31d"), Err(Edge::High));
    assert_eq!(show(Kind::Span, 0), "0s");
    assert_eq!(show(Kind::Span, 5400), "90m");
    assert_eq!(show(Kind::Span, 86_401), "86401s");
    assert_eq!(check(ttl, "1.5h"), Err(format!(r#"--ttl takes {SPAN} from 1m to 30d, not "1.5h""#)));
    assert_eq!(
        check(ttl, "31d"),
        Err(format!(r#"--ttl takes {SPAN} from 1m to 30d, "31d" is too large (the bound is 30d)"#))
    );
}
