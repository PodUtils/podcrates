//! The bounds of the crate against hostile templates: each one ends with a
//! refusal of one line, or with its text, and never fills the memory or runs
//! with no end.

use super::*;
use serde_json::json;

/// A pipeline of `json` that grows a text at each step: the value of one
/// function has the bound of the output, also when `len` consumes it.
#[test]
fn a_pipeline_that_grows_a_text_is_refused() {
    let template = format!("{{{{len (\"\\\"\"{})}}}}", " | json".repeat(24));
    let got = render(&template, &[]);
    assert!(
        matches!(&got, Err(Bad::TooLarge(_))),
        "a text that grows at each step was given: {:?}",
        got.map(|t| t.len())
    );
}

/// `println` with many arguments of one large field: the line has the bound
/// of the output before the join.
#[test]
fn println_of_many_large_fields_is_refused() {
    let big = "w".repeat(1 << 20);
    let template = format!("{{{{len (println{})}}}}", " .F".repeat(24));
    let got = render(&template, &[("F", big)]);
    assert!(
        matches!(&got, Err(Bad::TooLarge(_))),
        "a line of println over the limit was given: {:?}",
        got.map(|t| t.len())
    );
}

/// One wide cell over many short lines of one block pads each line to its
/// width: the aligned table has the bound of the output.
#[test]
fn a_table_that_pads_past_the_limit_is_refused() {
    let mut rows = vec![Data::text(&[("W", "w".repeat(1 << 20))])];
    rows.extend((0..64).map(|_| Data::text(&[("W", "a".to_string())])));
    let t = Template::parse("table {{.W}}\\tx").unwrap();
    let got = t.render_list(&rows, &[]);
    assert!(
        matches!(&got, Err(Bad::TooLarge(_))),
        "an aligned table over the limit was given: {:?}",
        got.map(|t| t.len())
    );
}

/// Many tabs on one line and many lines with none: the alignment works on
/// the cells, not on a square of the lines and the columns.
#[test]
fn many_tabs_and_many_lines_align_in_the_size_of_the_text() {
    let text = format!("{}x{}", "\t".repeat(200_000), "\n".repeat(200_000));
    let out = align(&text).unwrap();
    assert_eq!(out.len(), 200_000 * MIN_WIDTH + 1 + 200_000);
    assert_eq!(align("ab\tc\n\td").unwrap(), "ab        c\n          d");
}

/// A chain of fields with thousands of parts: the check and the render
/// read each prefix once, and refuse the field with one line.
#[test]
fn a_long_chain_of_fields_ends_with_one_line() {
    let chain = ".a".repeat(30_000);
    let template = format!("{{{{{chain}}}}}");
    let e = check(&template, &["b"]).unwrap_err();
    assert!(matches!(e, Bad::UnknownField { .. }), "{e:?}");
    let data = Data::typed(&[("a", json!({"a": 1}))], &[]);
    let e = Template::parse(&template).unwrap().render(&data).unwrap_err();
    let line = e.to_string();
    assert!(line.contains("is a number, so it has no field"), "{}", line.get(..200).unwrap_or(&line));
    assert!(!line.contains('\n'));
}

/// A letter that is not ASCII starts no word: the lexer refuses it, and
/// does not stop on it with no progress.
#[test]
fn a_letter_that_is_not_ascii_is_refused() {
    for template in ["{{\u{e9}}}", "{{len \u{e9}t\u{e9}}}", "{{.A | \u{3bb}}}"] {
        let e = render(template, &[("A", "a".into())]).unwrap_err();
        assert!(e.to_string().contains("is not a part of the template language"), "{template}: {e}");
    }
}

/// An action with a new line in it, and a key of the data with a control
/// character, give a refusal of one line.
#[test]
fn a_refusal_is_one_line_with_a_new_line_in_its_parts() {
    let data = Data::typed(&[("M", json!({"a\nb": 1, "c\u{1b}[2J": 2}))], &[]);
    for template in ["{{json `r`\\n-1}}", "{{json\t.M\n.M}}", "{{.M.nope}}", "{{index .M\n7}}"] {
        let e = Template::parse(template).and_then(|t| t.render(&data)).unwrap_err();
        let line = e.to_string();
        assert!(!line.contains(['\n', '\t', '\u{1b}']), "{template:?}: {line:?}");
    }
}

/// A small generator of templates from the words of the language, in the
/// place of a fuzz run of the tests: no template panics, and each refusal
/// is one line.
#[test]
fn generated_templates_never_panic() {
    const WORDS: &[&str] = &[
        "{{",
        "}}",
        "{{-",
        "-}}",
        " ",
        ".",
        ".A",
        ".A.B",
        ".L",
        ".M",
        ".N",
        "(",
        ")",
        "|",
        "\"s\"",
        "`r`",
        "0",
        "1",
        "-1",
        "99999999999999999999",
        "json",
        "index",
        "join",
        "upper",
        "lower",
        "len",
        "println",
        "range",
        "end",
        "if",
        "with",
        "else",
        "true",
        "false",
        "$x",
        "/*",
        "*/",
        "\\t",
        "\\n",
        "table ",
        "\t",
        "x",
        "\"",
        "\\",
        "é",
        "{",
        "}",
    ];
    let data = Data::typed(
        &[
            ("A", json!({"B": "b", "C": [1, 2]})),
            ("L", json!(["p", "q", {"k": null}])),
            ("M", json!({"k": "v", "j": [true]})),
            ("N", serde_json::Value::Null),
        ],
        &[],
    );
    let known = ["A", "L", "M", "N"];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..20_000 {
        let n = (next() % 24) as usize;
        let text: String = (0..n).map(|_| WORDS[(next() % WORDS.len() as u64) as usize]).collect();
        let lines = |r: Result<String, Bad>| {
            if let Err(e) = r {
                assert!(!e.to_string().contains('\n'), "{text:?}: {e}");
            }
        };
        let _ = check(&text, &known);
        let _ = list_template(Some(&text), &known);
        if let Ok(t) = Template::parse(&text) {
            lines(t.render(&data));
            lines(t.render_list(std::slice::from_ref(&data), &[("A", "AY")]));
        }
    }
}

/// Many reads of a large field borrow it: a field, `.`, a step of `index`
/// and the dot of `with` copy nothing, so the time of a render does not
/// grow with the size of the data. A copy of the list takes about 13 ms in
/// a debug build, so the template below took about a minute with a copy
/// for each read; with the borrow it takes milliseconds. The text that the
/// functions make has its own bound.
#[test]
fn many_reads_of_a_large_field_copy_nothing() {
    let list: Vec<String> = (0..200_000).map(|i| format!("item{i}")).collect();
    let data = Data::typed(&[("L", json!(list)), ("M", json!({"k": list}))], &[]);
    let one = "{{len .L}} {{len .}} {{index .L 7}} {{with .L}}{{len .}}{{end}} {{len (index .M \"k\")}};";
    let t = Template::parse(&one.repeat(700)).unwrap();
    let start = std::time::Instant::now();
    let out = t.render(&data).unwrap();
    let took = start.elapsed();
    assert!(out.starts_with("200000 2 item7 200000 200000;200000 "), "{}", &out[..60]);
    assert!(took < std::time::Duration::from_secs(5), "700 reads of a list of 200000 took {took:?}");
    let big = Data::typed(&[("S", json!("s".repeat(MAX_OUTPUT - 1)))], &[]);
    let e = Template::parse(&"{{len (println .S)}}".repeat(17)).unwrap().render(&big).unwrap_err();
    assert!(e.to_string().contains(&format!("made more than {MAX_MADE} bytes of text")), "{e}");
}
