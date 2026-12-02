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
];

/// The texts that are values of `r`, and the texts that are not.
fn values(r: &Rule) -> (Vec<String>, Vec<String>) {
    let spell = |n: u64| show(r.kind, n);
    let mut inside = vec![spell(r.lo), spell(r.hi), spell(r.lo + (r.hi - r.lo) / 2)];
    let mut outside: Vec<String> = Vec::new();
    if r.lo > 0 {
        outside.push(match r.kind {
            Kind::Milli => format!("0.{:03}", r.lo - 1),
            _ => (r.lo - 1).to_string(),
        });
    }
    if r.hi < u64::MAX {
        outside.push(match r.kind {
            Kind::Milli => format!("{}.001", r.hi / 1000),
            _ => (r.hi + 1).to_string(),
        });
    }
    outside.extend(["99999999999999999999999", "18446744073709551616"].map(String::from));
    if r.kind == Kind::Bytes {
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
