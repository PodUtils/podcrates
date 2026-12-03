//! The fuzz target of `pod-gotmpl` (T-1910): a `--format` template of
//! docker is untrusted text of the caller of podvm.

use pod_gotmpl::{Data, Template, check, list_template};
use serde_json::json;

use crate::{is_one_line, text};

/// The names of the verb of the target.
const KNOWN: [&str; 6] = ["ID", "Names", "State", "Config.Cmd", "Config.Labels", "Mounts"];

/// One row of a list verb, with the kinds of each value: a text, a list,
/// a map, a null and a field with a text of its own.
fn row(id: &str, names: serde_json::Value) -> Data {
    Data::typed(
        &[
            ("ID", json!(id)),
            ("Names", names),
            ("State", json!({"Status": "running", "Running": true, "Pid": 0})),
            ("Config.Cmd", json!(["sh", "-c", ""])),
            ("Config.Labels", json!({"team": "ci", "empty": ""})),
            ("Mounts", serde_json::Value::Null),
        ],
        &[("State", "running".to_string())],
    )
}

/// A template (`pod_gotmpl::Template::parse`, `check`, `list_template`,
/// `Template::render` of one row and `Template::render_list` of three
/// rows with `table`; new in `pod-gotmpl`, T-1675, from podvm's engine of
/// `--format`). No panic, no run with no end (the steps and the output
/// have bounds); each refusal is one line; a render gives the same answer
/// twice.
pub fn gotmpl_template(data: &[u8]) {
    let Some(input) = text(data) else { return };
    let one_line = |r: &Result<String, pod_gotmpl::Bad>| {
        if let Err(e) = r {
            let line = e.to_string();
            assert!(is_one_line(&line), "{input:?}: {line:?}");
        }
    };
    if let Err(e) = check(input, &KNOWN) {
        assert!(is_one_line(&e.to_string()), "{input:?}: {e}");
    }
    if let Err(e) = list_template(Some(input), &KNOWN) {
        assert!(is_one_line(&e.to_string()), "{input:?}: {e}");
    }
    let t = match Template::parse(input) {
        Ok(t) => t,
        Err(e) => return assert!(is_one_line(&e.to_string()), "{input:?}: {e}"),
    };
    let one = row("abc", json!(["web"]));
    let first = t.render(&one);
    one_line(&first);
    assert_eq!(first, t.render(&one), "{input:?}");
    let rows = [one, row("", json!([])), row("abcdefabcdef", json!(["db", "cache"]))];
    one_line(&t.render_list(&rows, &[("ID", "CONTAINER ID")]));
}
