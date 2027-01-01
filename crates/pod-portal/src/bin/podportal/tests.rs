//! The checks of pod-manual over the manual of `podportal`, the flags of
//! `podportal serve`, and the lines of the log.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use clap::{CommandFactory as _, FromArgMatches as _};
use pod_core::{Class, Failure, Stage};
use pod_manual::check::{assert_none, exit_codes, generated, help, model, texts, variables};
use pod_manual::{Manual, llms, roff, scan};
use pod_portal::{Code, Form, Note, Status};

use super::log::{Shape, line};

fn manual() -> Manual {
    super::manual("podportal")
}

/// The directory of the generated files.
fn man() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("man")
}

fn generated_files() -> [(PathBuf, String); 3] {
    let model = manual().for_repository();
    let index = llms::index(&model, &super::manual::docs(), super::manual::DOCS_BASE);
    [
        (man().join("podportal.bash"), pod_manual::completion::bash(&model)),
        (man().join("podportal.1"), roff::render(&model)),
        (man().join("llms.txt"), index),
    ]
}

const WRITE: &str = "run cargo test -p pod-portal --features cli -- --ignored write_the_generated_files";

#[test]
fn each_text_of_the_manual_keeps_the_rules() {
    let m = manual();
    assert_none(texts(&m));
    assert_none(model(&m));
    let names: Vec<_> = m.commands.iter().map(|c| c.name()).collect();
    let wanted = ["serve", "node", "connect", "status", "check-owner", "man"];
    let missing: Vec<_> = wanted.into_iter().filter(|name| !names.iter().any(|n| n == name)).collect();
    assert!(missing.is_empty() && names.len() == 1 + wanted.len(), "{missing:?} of {names:?}");
}

#[test]
fn the_manual_agrees_with_the_parser() {
    assert_none(pod_manual::clap::all_flags_agree(&manual(), super::Cli::command()));
    assert_none(pod_manual::clap::examples_parse(&manual(), super::Cli::command()));
}

#[test]
fn the_parser_enforces_the_rules() {
    use pod_manual::clap::{RuleInputs, rule_contracts};
    assert_none(rule_contracts(&manual(), super::Cli::command(), |c| match c.name().as_str() {
        "serve" => RuleInputs {
            args: &["--target", "test=@file"],
            values: &[("--kill-hung", "2s")],
            contexts: &[&["--status-socket"]],
        },
        "node" => RuleInputs { args: &["--to", "127.0.0.1:22"], ..RuleInputs::default() },
        _ => RuleInputs::default(),
    }));
}

#[test]
fn the_generated_files_equal_the_model() {
    for (path, want) in generated_files() {
        assert_none(generated(&path, &want, WRITE));
    }
}

/// Writes the generated files from the model.
#[test]
#[ignore = "it writes the files of the repository"]
fn write_the_generated_files() {
    std::fs::create_dir_all(man()).unwrap();
    for (path, want) in generated_files() {
        std::fs::write(&path, want).unwrap();
    }
}

/// Each variable that the code reads or removes is a fact, and each fact is
/// in the code; the pager of pod-manual reads its own.
#[test]
fn each_variable_of_the_code_is_a_fact() {
    let mut sources = scan::rust_sources(&[scan::src(env!("CARGO_MANIFEST_DIR"))]);
    sources.push((PathBuf::from("pod-manual/src/pager.rs"), scan::non_test(pod_manual::pager::SOURCE)));
    assert_none(variables(&manual(), &sources, &[]));
}

/// The table of the exit codes has each constant, and each class that a
/// code of an owner file gives.
#[test]
fn each_exit_code_has_a_fact() {
    let given: Vec<i32> =
        scan::exit_constants(include_str!("manual.rs"), "EXIT_").into_iter().map(|(_, n)| n).collect();
    assert_none(exit_codes(&manual(), &given));
    let of_a_target = Code::ALL.into_iter().filter(|code| code.status() == 502);
    for code in of_a_target {
        assert!(given.contains(&super::manual::code(code.class())), "{code}");
    }
}

#[test]
fn the_help_of_each_command_comes_from_the_model() {
    let m = manual();
    assert_none(help(&m));
    let root = m.root().expect("the root");
    assert!(root.groups.len() >= 2 && root.lead.len() >= 2, "{root:?}");
}

/// Each sentence that the program gives a client or a user keeps the text
/// rules of a command line.
#[test]
fn each_sentence_of_a_code_keeps_the_rules() {
    for code in Code::ALL {
        let faults = pod_manual::rules::faults(code.sentence(), pod_manual::rules::Kind::Description);
        assert!(faults.is_empty(), "{code}: {faults:?}");
    }
}

fn flags(words: &[&str]) -> Result<super::args::Flags, String> {
    let argv = ["podportal", "serve", "--target", "vm=127.0.0.1:2022"].into_iter().chain(words.iter().copied());
    let matches = super::Cli::command().try_get_matches_from(argv).map_err(|e| e.to_string())?;
    match super::Cli::from_arg_matches(&matches).map_err(|e| e.to_string())?.command {
        super::Cmd::Serve { flags } => Ok(*flags),
        _ => Err("not serve".into()),
    }
}

/// The settings of `podportal serve` with `words` and a made-up token.
fn settings(words: &[&str]) -> pod_portal::Settings {
    flags(words).unwrap().settings(super::args::Given::of("a-made-up-token-of-a-test")).unwrap()
}

/// The note of the memory names both flags with values that the parser takes
/// and that fit.
#[test]
fn a_memory_limit_under_the_most_gives_values_that_fit() {
    let limit = 64 << 20;
    let note = super::memory::over(&settings(&[]), limit).expect("the defaults are over 64 MiB");
    let text = note.fields["text"].as_str().unwrap();
    let faults = pod_manual::rules::faults(text, pod_manual::rules::Kind::Description);
    assert!(faults.is_empty(), "{faults:?}");
    assert!(text.contains("Give --max-connections 9, or --max-message 257KiB."), "{text}");
    for fits in [["--max-connections", "9"], ["--max-message", "257KiB"]] {
        assert!(super::memory::over(&settings(&fits), limit).is_none(), "{fits:?}");
    }
    assert!(super::memory::over(&settings(&[]), 1 << 30).is_none());
}

#[test]
fn the_flags_have_the_defaults_of_the_contract() {
    let f = flags(&[]).unwrap();
    assert_eq!((f.listen.to_string().as_str(), f.path.as_str()), ("0.0.0.0:8080", "/ws"));
    assert_eq!((f.token_header.as_str(), f.token_form), ("Authorization", Form::Text));
    assert_eq!((f.max_connections, f.max_message), (32, 1 << 20));
    assert_eq!((f.max_ahead, f.ahead_life), (32, Duration::from_secs(1800)));
    let secs = Duration::from_secs;
    assert_eq!((f.ping, f.dead_after, f.drain, f.wait_port), (secs(20), secs(60), secs(0), secs(0)));
    assert_eq!((f.queue, settings(&["--queue", "3s"]).queue), (secs(0), secs(3)));
    assert_eq!((f.resume, settings(&["--resume", "10m"]).resume), (secs(0), secs(600)), "off by default");
    assert_eq!(settings(&[]).stall_after, secs(120));
    assert_eq!(settings(&["--dead-after", "90s"]).stall_after, secs(180), "two times --dead-after");
    assert_eq!(settings(&["--stall-after", "10m"]).stall_after, secs(600));
    assert_eq!((f.log, f.allow_remote_target), (Shape::Json, false));
}

/// The path of a status socket has any length. A file name that leaves no room
/// for the name of the next socket stops the start.
#[test]
fn a_status_socket_has_a_file_name_of_240_bytes_at_most() {
    let start = |path: String| {
        let given = super::args::Given::of("a-made-up-token-of-a-test");
        flags(&["--status-socket", &path]).unwrap().settings(given).map(drop)
    };
    assert!(start(format!("/{}/s", "d/".repeat(500))).is_ok());
    assert!(start(format!("/run/{}", "s".repeat(240))).is_ok());
    let refused = start(format!("/run/{}", "s".repeat(241))).unwrap_err();
    assert_eq!(refused.class, Class::Usage);
    assert!(refused.chain().contains("--status-socket has 241 bytes"), "{}", refused.chain());
}

#[test]
fn a_flag_with_a_bad_value_is_refused() {
    assert_eq!(flags(&["--max-message", "4MiB", "--drain", "7d"]).unwrap().max_message, 4 << 20);
    for bad in [
        ["--max-message", "5MiB"],
        ["--max-message", "0"],
        ["--max-connections", "0"],
        ["--ahead-life", "0s"],
        ["--queue", "61s"],
        ["--resume", "2d"],
        ["--ping", "20"],
        ["--ping", "0s"],
        ["--dead-after", "1m30"],
        ["--stall-after", "0s"],
        ["--drain", "-1s"],
        ["--drain", "8d"],
        ["--wait-port", "2h"],
        ["--listen", "8080"],
        ["--log", "xml"],
        ["--token-form", "base64"],
    ] {
        assert!(flags(&bad).is_err(), "{bad:?}");
    }
    assert!(flags(&["--replace"]).is_err(), "the old server is at --status-socket");
    assert!(flags(&["--replace", "--status-socket", "/run/s"]).unwrap().replace);
    assert!(flags(&["--status-socket", "/run/s", "--kill-hung", "2s"]).is_err(), "it is a part of --replace");
    let hung = flags(&["--replace", "--status-socket", "/run/s", "--kill-hung", "2s"]).unwrap().kill_hung;
    assert_eq!((hung, flags(&[]).unwrap().kill_hung), (Some(Duration::from_secs(2)), None));
    assert!(flags(&["--token", "a-made-up-token-of-a-test"]).is_err(), "no flag takes a token");
}

/// A JSON line has the keys of the schema of each tool, the version first,
/// and a line of text has the same values.
#[test]
fn a_line_of_the_log_is_valid_under_the_schema_of_each_tool() {
    let schema = include_str!("../../../../../schemas/log.v1.schema.json");
    let schema: serde_json::Value = serde_json::from_str(schema).unwrap();
    let id = schema["$id"].as_str().unwrap().to_string();
    let (schemas, at) = pod_testkit::schema::compiled(&id, schema);
    let failure = Failure::new(Stage::Host, Class::TempFail, "port_in_use: another program listens");
    let time = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    for note in [
        Note::info("portal.up").with("listen", "127.0.0.1:1").with("targets", vec!["vm"]),
        Note::warn("portal.refused").with("code", "busy").with("count", 3u64),
        Note::error("portal.failed", &failure),
    ] {
        let json = line(Shape::Json, &note, time);
        assert!(json.starts_with(r#"{"schema":1,"time":"2027-01-15T08:00:00.000Z","level":""#), "{json}");
        assert!(json.ends_with("}\n") && json.matches('\n').count() == 1, "{json}");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(schemas.validate(&value, at).is_ok(), "{json}");
        let text = line(Shape::Text, &note, time);
        assert!(text.starts_with("2027-01-15T08:00:00.000Z ") && text.contains(note.event), "{text}");
    }
    let failed = line(Shape::Json, &Note::error("portal.failed", &failure), time);
    assert!(failed.ends_with("\"stage\":\"host\",\"class\":\"tempfail\"}\n"), "{failed}");
}

#[test]
fn the_status_for_a_person_has_one_line_for_each_part() {
    let status: Status = serde_json::from_value(serde_json::json!({
        "version": "1.2.3", "pid": 7, "since": "2027-01-15T08:00:00Z", "listen": "0.0.0.0:8080", "limit": 32,
        "open": 3, "away": 2, "resume_seconds": 600, "opened_total": 5, "ahead": 2, "ahead_limit": 32, "ahead_total": 9, "refused": { "busy": 2, "forbidden": 0 }, "accepts_failed": 3,
        "draining": false,
        "targets": [
            { "name": "vm", "kind": "owner_file", "open": 1, "last_error": "no_listener",
              "last_error_at": "2027-01-15T08:00:01Z" },
            { "name": "host", "kind": "address", "open": 0, "last_error": null, "last_error_at": null }
        ],
        "connections": [{ "id": 5, "target": "vm", "since": "2027-01-15T08:00:02Z", "bytes_in": 10, "bytes_out": 20,
                          "last_heard": "2027-01-15T08:00:03Z" }]
    }))
    .unwrap();
    let want = "podportal 1.2.3 (pid 7) on 0.0.0.0:8080 since 2027-01-15T08:00:00Z\n\
                connections: 1 of 32 open, 5 opened\n\
                ahead: 2 of 32 wait, 9 opened\n\
                away: 2 sessions wait, each one for 600 s\n\
                target vm (owner_file): 1 open, last error no_listener at 2027-01-15T08:00:01Z\n\
                target host (address): 0 open\n\
                refused busy: 2\n\
                accepts failed: 3\n\
                connection 5 to vm since 2027-01-15T08:00:02Z: 10 bytes in, 20 bytes out, heard at \
                2027-01-15T08:00:03Z\n";
    assert_eq!(super::board::shown(&status), want);
}

/// The binary has the allocator that ships: the allocator says it, not a feature.
#[test]
fn the_binary_runs_on_the_allocator_that_ships() {
    assert_eq!(pod_alloc::secure_level(), pod_alloc::SHIPS);
}

#[path = "../../../../pod-manual/tests/common/start.rs"]
mod start;

#[test]
fn a_small_command_builds_only_its_arguments() {
    start::assert_one_command::<super::Cli>(&["podportal", "status", "--json", "--socket", "missing"]);
}
