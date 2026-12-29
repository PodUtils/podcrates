use super::*;
use crate::testing::Dir;

fn command(headers: &[&'static str]) -> Command {
    let dir = std::env::temp_dir();
    let (program, headers) = (dir.join("x"), headers.to_vec());
    let limit = std::time::Duration::from_secs(20);
    Command { program, args: Vec::new(), dir, headers, variables: Vec::new(), limit, proof: None }
}

fn output(headers: &[&'static str], out: &str) -> Result<Vec<(String, String)>, Error> {
    let read = of_output(&command(headers), out.as_bytes())?;
    Ok(read.into_iter().map(|(name, value)| (name.to_string(), value.to_string())).collect())
}

#[test]
fn the_output_gives_each_header_of_the_config() {
    let out = r#" {"headers": {"cookie": "a=\"1\"; b=\\\/\u0041", "X-Token": "t"}} "#;
    let read = output(&["X-Token", "Cookie"], out).unwrap();
    assert_eq!(read, [("X-Token".to_string(), "t".to_string()), ("Cookie".into(), r#"a="1"; b=\/A"#.into())]);
}

/// An output of another form is refused, and no part of it is in the words.
#[test]
fn an_output_of_another_form_is_refused_and_not_quoted() {
    for out in [
        "",
        "made-up",
        r#"{"headers": "made-up"}"#,
        r#"{"headers": {}}"#,
        r#"{"headers": {"Cookie": 7}}"#,
        r#"{"headers": {"Cookie": ""}}"#,
        r#"{"headers": {"Cookie": "made-up\n"}}"#,
        r#"{"headers": {"Cookie": "made-up\u00"}}"#,
        r#"{"headers": {"Cookie": "\ud800made-up"}}"#,
        r#"{"headers": {"X-Other": "made-up"}}"#,
        r#"{"headers": {"Cookie": "made-up", "X-Other": "made-up"}}"#,
    ] {
        let e = output(&["Cookie"], out).expect_err(out);
        assert_eq!(e.exit_code(), 78, "{out}");
        assert!(!e.to_string().contains("made-up"), "{e}");
    }
}

/// A cookie has spaces. A file of two lines is not one value.
#[test]
fn a_file_has_one_line() {
    let dir = Dir::new("secret-file");
    let (_, value) = of_file(("Cookie", dir.file("one", "a=1; b=2\r\n"))).unwrap();
    assert_eq!(value.as_str(), "a=1; b=2");
    for text in ["", "\n", "made\nup"] {
        let e = of_file(("Cookie", dir.file("bad", text))).map(drop).expect_err(text);
        assert_eq!(e.exit_code(), 78, "{e}");
    }
    assert_eq!(of_file(("Cookie", dir.0.join("none"))).map(drop).unwrap_err().word(), "config");
}
