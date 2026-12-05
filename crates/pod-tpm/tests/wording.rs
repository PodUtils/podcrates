//! The lines that a user reads: an error of this crate names what the TPM
//! or the file has and what the tool does not do, never "the crate". The
//! user of a program does not know which crate a line comes from.

mod common;

use common::unhex;
use pod_tpm::wire::response;
use std::path::Path;

/// The string literals of one line of source, with the comment of the line
/// removed. An escaped quote stays in its literal.
fn literals(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (&mut current, c) {
            (None, '/') if chars.peek() == Some(&'/') => break,
            (None, '\'') => {
                // A char literal such as '"': skip it whole.
                let rest: String = chars.clone().take(3).collect();
                if rest.starts_with("\\") {
                    chars.nth(2);
                } else if rest.chars().nth(1) == Some('\'') {
                    chars.nth(1);
                }
            }
            (None, '"') => current = Some(String::new()),
            (Some(text), '\\') => {
                text.push('\\');
                if let Some(next) = chars.next() {
                    text.push(next);
                }
            }
            (Some(_), '"') => found.extend(current.take()),
            (Some(text), _) => text.push(c),
            (None, _) => {}
        }
    }
    // A literal that goes on to the next line counts by its first part.
    found.extend(current);
    found
}

fn has_word_crate(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word.eq_ignore_ascii_case("crate"))
}

fn scan(dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            for (n, line) in source.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for text in literals(line).into_iter().filter(|text| has_word_crate(text)) {
                    found.push(format!("{}:{}: {text}", path.display(), n + 1));
                }
            }
        }
    }
}

/// No string literal of the source says "crate": each error text, each
/// step and each refusal comes from a literal.
#[test]
fn no_text_of_the_source_names_the_crate() {
    let mut found = Vec::new();
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
    assert!(found.is_empty(), "texts that name the crate:\n{}", found.join("\n"));
}

/// The scan finds a literal with the word, also after an escaped quote, and
/// skips a comment and a path such as `crate::`.
#[test]
fn the_scan_finds_the_word_in_a_literal_only() {
    let hit = literals(r#"    Err("a \"key\" that the crate does not take".into()) // crate"#);
    assert_eq!(hit.len(), 1, "{hit:?}");
    assert!(has_word_crate(&hit[0]));
    assert!(literals("use crate::wire; // the crate").iter().all(|text| !has_word_crate(text)));
    assert!(literals(r#"let q = '"'; let t = "crates of the tool";"#).iter().all(|text| !has_word_crate(text)));
}

/// A line that a test reaches: the answer of a TPM 1.2 names the version
/// that the tool speaks, not the crate.
#[test]
fn a_reached_line_names_no_crate() {
    let old = response(&unhex("00c4 0000000a 00000000"), 0).err().unwrap().to_string();
    assert!(old.contains("TPM 1.2") && !has_word_crate(&old), "{old}");
}
