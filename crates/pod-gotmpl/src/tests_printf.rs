//! The function `printf`: the output of Go's `fmt.Sprintf` for each verb,
//! flag and error text, and the refusals.
//!
//! The vectors come from Go's `src/fmt/fmt_test.go` (the tables
//! `fmtTests` and `startests`) and from the error texts of
//! `src/fmt/doc.go`. A Go `int` is a JSON integer, a Go `rune` the integer
//! of its code point. The vectors marked "print.go" follow the code of
//! `badVerb` and `fmtInteger` in `src/fmt/print.go`; Go's tests have no
//! vector of these exact arguments.

use super::*;
use crate::printf::{Arg, Fail, sprintf};
use serde_json::json;

fn go(format: &str, args: &[Value]) -> String {
    let a: Vec<Arg<'_>> = args.iter().map(|v| (v, None)).collect();
    match sprintf(format, &a) {
        Ok(t) => t,
        Err(Fail::Refuse(why)) => format!("REFUSED: {why}"),
        Err(Fail::TooLarge) => "TOO LARGE".to_string(),
    }
}

fn zero_fill(prefix: &str, width: usize, suffix: &str) -> String {
    format!("{prefix}{}{suffix}", "0".repeat(width - suffix.len()))
}

fn check(cases: &[(&str, Vec<Value>, &str)]) {
    for (format, args, want) in cases {
        assert_eq!(go(format, args), *want, "printf {format:?} {args:?}");
    }
}

#[test]
fn printf_strings_and_quotes_as_fmt_test() {
    let az = "abcdefghijklmnopqrstuvwxyz";
    // fmt_test.go, fmtTests.
    check(&[
        ("%s", vec![json!("abc")], "abc"),
        ("%q", vec![json!("abc")], r#""abc""#),
        ("%v", vec![json!("abc")], "abc"),
        ("%q", vec![json!("")], r#""""#),
        ("%q", vec![json!("\"")], r#""\"""#),
        ("%q", vec![json!("`")], "\"`\""),
        ("%q", vec![json!("\n")], r#""\n""#),
        ("%q", vec![json!(r"\n")], r#""\\n""#),
        ("%q", vec![json!("日本語")], r#""日本語""#),
        ("%+q", vec![json!("日本語")], r#""\u65e5\u672c\u8a9e""#),
        ("%q", vec![json!("\x07\x08\x0c\n\r\t\x0b\"\\")], r#""\a\b\f\n\r\t\v\"\\""#),
        ("%+q", vec![json!("\x07\x08\x0c\n\r\t\x0b\"\\")], r#""\a\b\f\n\r\t\v\"\\""#),
        ("%q", vec![json!("☺")], r#""☺""#),
        ("% q", vec![json!("☺")], r#""☺""#),
        ("%+q", vec![json!("☺")], r#""\u263a""#),
        ("%10q", vec![json!("⌘")], r#"       "⌘""#),
        ("%+10q", vec![json!("⌘")], r#"  "\u2318""#),
        ("%-10q", vec![json!("⌘")], r#""⌘"       "#),
        ("%+-10q", vec![json!("⌘")], r#""\u2318"  "#),
        ("%010q", vec![json!("⌘")], r#"0000000"⌘""#),
        ("%+010q", vec![json!("⌘")], r#"00"\u2318""#),
        ("%-010q", vec![json!("⌘")], r#""⌘"       "#),
        ("%+-010q", vec![json!("⌘")], r#""\u2318"  "#),
        ("%q", vec![json!("\u{10ffff}")], r#""\U0010ffff""#),
        ("%+q", vec![json!("\u{10ffff}")], r#""\U0010ffff""#),
        ("%5s", vec![json!("abc")], "  abc"),
        ("%2s", vec![json!("\u{263a}")], " ☺"),
        ("%-5s", vec![json!("abc")], "abc  "),
        ("%05s", vec![json!("abc")], "00abc"),
        ("%5s", vec![json!(az)], az),
        ("%.5s", vec![json!(az)], "abcde"),
        ("%.0s", vec![json!("日本語日本語")], ""),
        ("%.5s", vec![json!("日本語日本語")], "日本語日本"),
        ("%.10s", vec![json!("日本語日本語")], "日本語日本語"),
        ("%08q", vec![json!("abc")], r#"000"abc""#),
        ("%-8q", vec![json!("abc")], r#""abc"   "#),
        ("%.5q", vec![json!(az)], r#""abcde""#),
        ("%.3q", vec![json!("日本語日本語")], r#""日本語""#),
        ("%.1q", vec![json!("日本語")], r#""日""#),
        ("%0-5s", vec![json!("abc")], "abc  "),
        ("%q", vec![json!(["a", "b"])], r#"["a" "b"]"#),
    ]);
}

#[test]
fn printf_integers_and_runes_as_fmt_test() {
    // fmt_test.go, fmtTests.
    check(&[
        ("%d", vec![json!(12345)], "12345"),
        ("%v", vec![json!(12345)], "12345"),
        ("%d", vec![json!(-12345)], "-12345"),
        ("%d", vec![json!(u64::MAX)], "18446744073709551615"),
        ("%d", vec![json!(i64::MIN)], "-9223372036854775808"),
        ("%.d", vec![json!(0)], ""),
        ("%.0d", vec![json!(0)], ""),
        ("% d", vec![json!(12345)], " 12345"),
        ("%+d", vec![json!(12345)], "+12345"),
        ("%+d", vec![json!(-12345)], "-12345"),
        ("%10d", vec![json!(12345)], "     12345"),
        ("%10d", vec![json!(-12345)], "    -12345"),
        ("%+10d", vec![json!(12345)], "    +12345"),
        ("%010d", vec![json!(12345)], "0000012345"),
        ("%010d", vec![json!(-12345)], "-000012345"),
        ("%068d", vec![json!(1)], &zero_fill("", 68, "1")),
        ("%068d", vec![json!(-1)], &zero_fill("-", 67, "1")),
        ("%.68d", vec![json!(-42)], &zero_fill("-", 68, "42")),
        ("%+.68d", vec![json!(42)], &zero_fill("+", 68, "42")),
        ("% .68d", vec![json!(42)], &zero_fill(" ", 68, "42")),
        ("% +.68d", vec![json!(42)], &zero_fill("+", 68, "42")),
        ("%d", vec![json!([1, 2, 15])], "[1 2 15]"),
        ("%+d", vec![json!([1, 11, 111])], "[+1 +11 +111]"),
        ("%+v", vec![json!([1, 11, 111])], "[1 11 111]"),
        ("%q", vec![json!(0)], r"'\x00'"),
        ("%+q", vec![json!(0)], r"'\x00'"),
        ("%q", vec![json!(u32::from('"'))], r#"'"'"#),
        ("%q", vec![json!(u32::from('\''))], r"'\''"),
        ("%q", vec![json!(u32::from('`'))], "'`'"),
        ("%q", vec![json!(u32::from('x'))], "'x'"),
        ("%q", vec![json!(u32::from('ÿ'))], "'ÿ'"),
        ("%+q", vec![json!(u32::from('ÿ'))], r"'\u00ff'"),
        ("%q", vec![json!(u32::from('\n'))], r"'\n'"),
        ("%q", vec![json!(0x263a)], "'☺'"),
        ("%+q", vec![json!(0x263a)], r"'\u263a'"),
        ("% q", vec![json!(0x263a)], "'☺'"),
        ("%.0q", vec![json!(0x263a)], "'☺'"),
        ("%10q", vec![json!(0x2318)], "       '⌘'"),
        ("%+10q", vec![json!(0x2318)], r"  '\u2318'"),
        ("%-10q", vec![json!(0x2318)], "'⌘'       "),
        ("%010q", vec![json!(0x2318)], "0000000'⌘'"),
        ("%+010q", vec![json!(0x2318)], r"00'\u2318'"),
        ("%q", vec![json!(0x0e00)], r"'\u0e00'"),
        ("%q", vec![json!(0x10ffff)], r"'\U0010ffff'"),
        ("%q", vec![json!(-1)], "'\u{fffd}'"),
    ]);
}

#[test]
fn printf_errors_as_go() {
    // doc.go, the error texts.
    check(&[
        ("%d", vec![json!("hi")], "%!d(string=hi)"),
        ("hi", vec![json!("guys")], "hi%!(EXTRA string=guys)"),
        ("hi%d", vec![], "hi%!d(MISSING)"),
        ("%*s", vec![json!(4.5), json!("hi")], "%!(BADWIDTH)hi"),
        ("%.*s", vec![json!(4.5), json!("hi")], "%!(BADPREC)hi"),
    ]);
    // fmt_test.go, fmtTests ("erroneous things") and startests.
    check(&[
        ("", vec![Value::Null], "%!(EXTRA <nil>)"),
        ("", vec![json!(2)], "%!(EXTRA int=2)"),
        ("no args", vec![json!("hello")], "no args%!(EXTRA string=hello)"),
        ("%s %", vec![json!("hello")], "hello %!(NOVERB)"),
        ("%s %.2", vec![json!("hello")], "hello %!(NOVERB)"),
        ("%017091901790959340919092959340919017929593813360", vec![json!(0)], "%!(NOVERB)%!(EXTRA int=0)"),
        ("%184467440737095516170v", vec![json!(0)], "%!(NOVERB)%!(EXTRA int=0)"),
        ("%010.2", vec![json!("12345")], "%!(NOVERB)%!(EXTRA string=12345)"),
        ("%2147483648d", vec![json!(42)], "%!(NOVERB)%!(EXTRA int=42)"),
        ("%-2147483648d", vec![json!(42)], "%!(NOVERB)%!(EXTRA int=42)"),
        ("%.2147483648d", vec![json!(42)], "%!(NOVERB)%!(EXTRA int=42)"),
        ("%*d", vec![json!(4), json!(42)], "  42"),
        ("%-*d", vec![json!(4), json!(42)], "42  "),
        ("%*d", vec![json!(-4), json!(42)], "42  "),
        ("%-*d", vec![json!(-4), json!(42)], "42  "),
        ("%.*d", vec![json!(4), json!(42)], "0042"),
        ("%*.*d", vec![json!(8), json!(4), json!(42)], "    0042"),
        ("%0*d", vec![json!(4), json!(42)], "0042"),
        ("%*d", vec![Value::Null, json!(42)], "%!(BADWIDTH)42"),
        ("%*d", vec![json!(10_000_000), json!(42)], "%!(BADWIDTH)42"),
        ("%*d", vec![json!(-10_000_000), json!(42)], "%!(BADWIDTH)42"),
        ("%.*d", vec![Value::Null, json!(42)], "%!(BADPREC)42"),
        ("%.*d", vec![json!(-1), json!(42)], "%!(BADPREC)42"),
        ("%.*d", vec![json!(10_000_000), json!(42)], "%!(BADPREC)42"),
        ("%.*d", vec![json!(1u64 << 63), json!(42)], "%!(BADPREC)42"),
        ("%.*d", vec![json!(u64::MAX), json!(42)], "%!(BADPREC)42"),
        ("%*d", vec![json!(5), json!("foo")], "%!d(string=  foo)"),
        ("%*% %d", vec![json!(20), json!(5)], "% 5"),
        ("%*", vec![json!(4)], "%!(NOVERB)"),
    ]);
    // print.go: badVerb prints the type and the value with %v and the same
    // flags; the verb goes into each element of a list and a map.
    check(&[
        ("%s", vec![json!(5)], "%!s(int=5)"),
        ("%+s", vec![json!(5)], "%!s(int=+5)"),
        ("%q", vec![json!(true)], "%!q(bool=true)"),
        ("%d", vec![json!(1.5)], "%!d(float64=1.5)"),
        ("%s", vec![json!(u64::MAX)], "%!s(uint64=18446744073709551615)"),
        ("%.1d", vec![json!("abc")], "%!d(string=a)"),
        ("%d", vec![json!(["a", 1])], "[%!d(string=a) 1]"),
        ("%d", vec![json!({"k": "v"})], "map[%!d(string=k):%!d(string=v)]"),
        ("%s", vec![Value::Null], "%!s(<nil>)"),
        ("%d %d", vec![json!(1)], "1 %!d(MISSING)"),
        (
            "%d",
            vec![json!(1), json!(["a"]), json!({"k": 1})],
            "1%!(EXTRA []interface {}=[a], map[string]interface {}=map[k:1])",
        ),
        ("100%%", vec![], "100%"),
    ]);
}

/// The values print as `go_text` prints them, so `printf "%v"` gives the
/// text of `{{.X}}` and of `println`. Go prints `<nil>` for a null; this
/// crate prints a dash (the value is not known).
#[test]
fn printf_values_keep_the_text_of_the_crate() {
    check(&[
        ("%v", vec![json!(true)], "true"),
        ("%6v", vec![json!(false)], " false"),
        ("%v", vec![json!(2.5)], "2.5"),
        ("%v", vec![json!([1, "hello", 2.5, null])], "[1 hello 2.5 -]"),
        ("%v", vec![json!({"b": [1], "a": "x"})], "map[a:x b:[1]]"),
        ("%v", vec![Value::Null], "-"),
        ("%3v", vec![Value::Null], "  -"),
        ("%3v", vec![json!(["a", "b"])], "[  a   b]"),
        ("%07v", vec![json!(-2.5)], "-0002.5"),
        ("% v", vec![json!(2.5)], " 2.5"),
    ]);
    assert!(go("%.2v", &[json!(2.5)]).starts_with("REFUSED: printf takes no precision"));
}

#[test]
fn printf_refuses_each_verb_outside_the_set_by_name() {
    for (format, part) in [
        ("%x", "`%x`"),
        ("%-5x", "`%-5x`"),
        ("%t", "`%t`"),
        ("%T", "`%T`"),
        ("%☠", "`%☠`"),
        ("%#v", "`%#v`"),
        ("%[1]d", "`%[1]d`"),
        ("%.[2]d", "`%.[2]d`"),
        ("%.-3d", "`%.-`"),
        ("%.", "`%.`"),
        ("ok %s then %e", "`%e`"),
    ] {
        let got = go(format, &[json!(1), json!(2)]);
        assert!(got.starts_with("REFUSED: printf reads the verbs %s, %d, %v and %q"), "{format}: {got}");
        assert!(got.ends_with(&format!("the format has {part}")), "{format}: {got}");
    }
}

/// `printf` in a template: a field, a pipeline, the text of a field, and
/// the refusal at the parse for a format in the template.
#[test]
fn printf_in_a_template() {
    let row = Data::typed(
        &[
            ("Name", json!("/web")),
            ("Size", json!(42)),
            ("State", json!({"Status": "running"})),
            ("Cmd", json!(["sh", "-c"])),
            ("Format", json!("%x")),
        ],
        &[("State", "running".to_string())],
    );
    let run = |t: &str| Template::parse(t).and_then(|t| t.render(&row)).map_err(|e| e.to_string());
    assert_eq!(run(r#"{{printf "%s" .Name}}"#).unwrap(), "/web");
    assert_eq!(run(r#"{{.Name | printf "%-6s|"}}"#).unwrap(), "/web  |");
    assert_eq!(run(r#"{{printf "%05d %q" .Size .State}}"#).unwrap(), r#"00042 "running""#);
    assert_eq!(run(r#"{{printf "%v=%d" .Cmd .Name}}"#).unwrap(), "[sh -c]=%!d(string=/web)");
    assert_eq!(run(r#"{{printf "%s"}}"#).unwrap(), "%!s(MISSING)");
    assert_eq!(run(r#"{{printf "%s" .Name 7}}"#).unwrap(), "/web%!(EXTRA int=7)");
    let e = Template::parse(r#"{{printf "%x" .Name}}"#).unwrap_err().to_string();
    assert_eq!(
        e,
        r#"in {{printf "%x" .Name}}: printf reads the verbs %s, %d, %v and %q with the flags -, +, 0 and space, a width and a precision, and %%; the format has `%x`"#
    );
    let e = run("{{printf .Format .Name}}").unwrap_err();
    assert!(e.starts_with("in {{printf .Format .Name}}: printf reads the verbs") && e.ends_with("`%x`"), "{e}");
    assert_eq!(run("{{printf}}").unwrap_err(), "in {{printf}}: printf takes 1 or more argument(s), and it has 0");
    assert_eq!(
        run("{{printf 5}}").unwrap_err(),
        "in {{printf 5}}: the first argument of printf is the format, a string"
    );
}

/// A width of Go's limit over a long list ends with one line, not with a
/// text past `MAX_OUTPUT`.
#[test]
fn printf_output_is_bounded() {
    let items: Vec<Value> = (0..100).map(Value::from).collect();
    assert_eq!(go("%1000000d", &[Value::Array(items)]), "TOO LARGE");
    let row = Data::typed(&[("L", json!(vec![0; 100]))], &[]);
    let e = Template::parse(r#"{{printf "%1000000d" .L}}"#).unwrap().render(&row).unwrap_err();
    assert_eq!(e, Bad::TooLarge(format!("the output of the template is larger than {MAX_OUTPUT} bytes")));
}
