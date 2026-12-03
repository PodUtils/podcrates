# pod-gotmpl

docker's `--format` templates: a bounded part of Go's `text/template`, over
JSON values. A tool that copies docker's command line (`ps`, `images`,
`inspect`, `system info`) gives each row or each document as fields, and the
crate prints the text of docker or refuses the template with one line
(PodUtils/podvm#703). The code came from podvm (`crates/podvm/src/format.rs`
and `crates/podvm/src/format/` at `2497a26`; `SOURCES`).

The crate has no runtime, no C and no I/O. It depends on `serde_json` and
on `pod-core` with no default feature (the line of a refusal).

## Use

```rust
use pod_gotmpl::{Data, Template, list_template};
use serde_json::json;

// One document.
let doc = Data::typed(&[("Config.Cmd", json!(["sh", "-c", "true"]))], &[]);
let t = Template::parse("{{json .Config.Cmd}} {{index .Config.Cmd 0}}")?;
assert_eq!(t.render(&doc)?, r#"["sh","-c","true"] sh"#);

// The rows of a list verb, checked before the loop over the records.
let known = ["ID", "Names"];
if let Some(t) = list_template(Some("table {{.ID}}\\t{{.Names}}"), &known)? {
    let rows = vec![Data::text(&[("ID", "abc".into()), ("Names", "web".into())])];
    print!("{}", t.render_list(&rows, &[("ID", "CONTAINER ID")])?);
}
```

## The language

| Part | What |
| --- | --- |
| Fields | `.` (the whole object), `.A.B`; a registered name can hold dots (`Exec.Shares`); the longest registered name that starts the chain wins, then the keys of its value |
| Literals | strings in `"..."` (the escapes `\n`, `\t`, `\\`, `\"`) and in backquotes; integers (`i64`); `true` and `false` |
| Pipelines | `( )`, `|` (the value goes last to the next function) |
| Actions | `{{ }}`, the trim markers `{{-` and `-}}`, comments `{{/* */}}`, `range PIPELINE` ... `end` (a list, or a map in the order of its keys; a null is an empty list) |
| Blocks with `else` | `range` ... `else` ... `end` (the `else` part for an empty list or map); `if PIPELINE` ... `else if PIPELINE` ... `else` ... `end`; `with PIPELINE` ... `else with PIPELINE` ... `else` ... `end` (the body takes the value as its dot). A value is empty as in Go: `false`, a zero, `""`, an empty list or map, and a null |
| Functions | `json`, `index` (a list by a number, a map by a string; a key that a map has not gives an empty string), `join`, `upper`, `lower`, `len`, `println` ([`FUNCS`]) |
| Refused by name | `define`, `template`, `block`, `break`, `continue`, `nil`, a variable (`$`), and each other function (`printf`, `eq`, `and`, `not`) |
| docker's reading | `json` alone is `{{json .}}`; a `table` prefix lays out the rows; `\t` and `\n` in the text are a tab and a new line |

The text of a value (`go_text`): `[a b]` for a list, `map[k:v]` for a map
(keys in order), a number or a string as it is, and a dash for a null (the
value is not known). A field can give its own text for `{{.X}}`
(`Typed::plain`): `{{.State}}` prints the word, and `{{json .State}}` the
object. `json` prints the keys of a map in the order of `serde_json` (sorted,
unless a consumer turns on its feature `preserve_order`).

## The table

`table` gives a header line: a name of `headers` for a field (`ID` of `ps`
is `CONTAINER ID`), else each word of the name in capitals (`CreatedAt` is
`CREATED AT`). `align` lays out the columns at each tab as Go's tabwriter
does in docker's CLI: a block of consecutive lines with a cell in a column
has one width, the widest cell plus 3 spaces (`PADDING`), at least 10
(`MIN_WIDTH`). `table` alone is the verb's own table
(`is_default_table`); `table` for a verb that prints one document is
refused (`Bad::Table`).

## API

| Item | What |
| --- | --- |
| `Template::parse(text)` | parse docker's reading of `--format` |
| `Template::check(known)` | each field at the root against the names of the verb, with no record (call it before the loop over the records: an empty list reads no field) |
| `Template::render(&Data)` | one document |
| `Template::render_list(&[Data], headers)` | each row on its own line; with `table`, the header and the alignment |
| `Template::is_table`, `is_default_table` | the prefix |
| `Data::text`, `Data::documents`, `Data::typed`, `Data::with_root` | the fields as text, as text that holds JSON documents, as JSON values with their own text; the object of `.` |
| `list_template(template, known)` | parse and check the template of a list verb; `None` for no template and for `table` alone |
| `check(template, known)` | parse and check the template of a verb that prints one document |
| `render`, `render_with_documents`, `render_typed` | parse and render one document in one call |
| `go_text(&Value)`, `header(chain, overrides)`, `align(text)` | the text of a value, the name of a column, the alignment |
| `Bad` | `Unterminated`, `Unsupported`, `UnknownField` (with the known names), `Parse` and `Exec` (the action and why), `TooLarge`, `TooDeep`, `Table`; `Display` is one line; `short()` leaves out the known names |
| `MAX_TEMPLATE`, `MAX_DEPTH`, `MAX_OUTPUT`, `MAX_STEPS`, `MAX_MADE` | 64 KiB of template, 16 levels of the blocks and `( )`, 16 MiB of output and of each value, 1,000,000 steps, 256 MiB of text that the functions of one render make |

## The bounds

No input panics or runs with no end; each bound ends with one line.

* The template has at most 64 KiB, and the blocks (`range`, `if`,
  `with`, each `else if` and `else with`) and `( )` nest at most 16 levels.
* A run has at most 1,000,000 steps (an action, a command, a pass of
  `range`) and 16 MiB of output.
* The text that one function gives has at most 16 MiB: a pipeline of `json`
  that doubles a text at each step stops, also when `len` consumes it.
  `println` stops before the join. The functions of one render make at
  most 256 MiB of text together (`MAX_MADE`): `json` of a large field at
  each step stops.
* A read copies nothing: a field, `.`, an element of `range`, the dot of
  `with`, a step of `index` and a string literal borrow their value. The
  time of a read does not grow with the size of the value.
* The aligned table has at most 16 MiB: one wide cell over many short lines
  pads each line. The alignment works on the cells, not on a square of the
  lines and the columns.
* A chain of fields with thousands of parts reads each prefix once.
* The text of a refusal goes through `pod_core::text::one_line`: an action
  with a new line or a key of the data with a control character gives one
  line.

## Settings

None. The crate reads no variable and keeps no global state.

## What stays in podvm

The wiring of the verbs (`ps`, `images`, `inspect`, `system info`): the
fields of each verb, its names of columns and its own default table.

## Adoption map

### podvm (PodUtils/podvm#703)

| podvm | pod-gotmpl |
| --- | --- |
| `crate::format::{Template, Data, Typed, Bad}` | `pod_gotmpl::{Template, Data, Typed, Bad}` |
| `format::list_template`, `format::check` | `pod_gotmpl::list_template`, `pod_gotmpl::check` |
| `format::check_with_documents(t, known, documents)` | `pod_gotmpl::check(t, known)` (the documents did not change the check) |
| `format::render_with_documents`, `format::go_text` | `pod_gotmpl::render_with_documents`, `pod_gotmpl::go_text` |
| `format::render`, `format::render_typed` (tests only) | `pod_gotmpl::render`, `pod_gotmpl::render_typed` (public) |
| `Template.table` (a field of the module) | `Template::is_table()` |
| `format/tests.rs` | `src/tests.rs` (the same names) |

Changed texts: a refusal names no consumer ("that this --format reads",
"the limit is 65536", "the limit"; "a null (the value is not known)"); a
character that the language does not take is "not a part of the template
language". A letter that is not ASCII (`{{é}}`) is refused; podvm's lexer
stops on it with no progress and fills the memory.

## Tests

`cargo test -p pod-gotmpl --all-features`:

* `src/tests.rs` (from podvm): 57 templates against one row with their text
  or their refusal, the bounds of the template and of the output, the check
  with no record; one table of the alignment.
* `src/tests_bounds.rs`: a pipeline of `json` that grows a text; `println`
  of many large fields; a table that pads past the limit; many tabs and
  many lines; a chain of 30,000 fields; a letter that is not ASCII; a
  refusal with a new line in its parts; 20,000 generated templates with no
  panic and each refusal one line.

The plants `scripts/plants/gotmpl-value-unbounded`,
`gotmpl-table-unbounded` and `gotmpl-refusal-lines` remove the bound of a
value, the bound of the table and the one line of a refusal: each test
fails.
