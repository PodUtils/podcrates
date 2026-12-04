//! The command line `pod-trial` (feature `cli`): its exit codes, the one
//! table of its facts, the line of a cell, and its manual from the command
//! tree of its parser, read by `pod_manual::clap`.

use pod_manual::{Example, Exit, Group, Manual};

use crate::Error;
use crate::record::Cell;

/// The run wrote the evidence, or the check holds.
pub const EXIT_OK: i32 = 0;
/// A usage error of the command line (`pod_core` class `Usage`).
pub const EXIT_USAGE: i32 = 64;
/// The manifest or the directory is not there (class `NotFound`).
pub const EXIT_NOT_FOUND: i32 = 66;
/// A file cannot be read, or the host cannot run a trial (class
/// `Unavailable`).
pub const EXIT_UNAVAILABLE: i32 = 69;
/// A file of the evidence cannot be written (class `CantCreate`).
pub const EXIT_CANT_CREATE: i32 = 73;
/// The evidence does not hold (class `Refused`).
pub const EXIT_REFUSED: i32 = 77;
/// The manifest cannot be used, or the directory of a run is not empty
/// (class `Config`).
pub const EXIT_CONFIG: i32 = 78;

/// The exit code of `error`: the code of its class, from the one table of
/// `pod_core`.
pub fn code(error: &Error) -> i32 {
    i32::from(error.class().exit_code())
}

/// The lines of a failure: the class and the reason, then one line for each
/// other refusal.
pub fn lines(error: &Error) -> Vec<String> {
    let head = format!("pod-trial: {}", error.class().name());
    match error {
        Error::Refused(all) => all.iter().map(|r| format!("{head}: {r}")).collect(),
        _ => vec![format!("{head}: {}", error.why())],
    }
}

/// The line of a cell: the case, the status, the ok trials of the runs,
/// the median of the work metric and of the wall time, or the reason.
pub fn cell_line(cell: &Cell, work: &str) -> String {
    let mut line = format!("{} {} {}/{}", cell.case, cell.status.name(), cell.n_ok, cell.n);
    if let Some(s) = cell.metrics.get(work) {
        line.push_str(&format!(" {work}={}", s.median));
    }
    if let Some(s) = &cell.wall_ns {
        line.push_str(&format!(" wall_ms={:.3}", s.median / 1e6));
    }
    if let Some(why) = &cell.reason {
        line.push_str(&format!(": {}", pod_core::text::one_line(why)));
    }
    line
}

/// The exit codes and the variables of `pod-trial`, as facts.
pub fn facts() -> pod_manual::Facts {
    let exits = vec![
        Exit::new(EXIT_OK, "ok", "The run wrote the evidence, or the check holds."),
        Exit::new(EXIT_USAGE, "usage", "A usage error of the command line."),
        Exit::new(EXIT_NOT_FOUND, "notfound", "The manifest or the directory of the evidence is not there."),
        Exit::new(EXIT_UNAVAILABLE, "unavailable", "A file cannot be read, or the host cannot run a trial."),
        Exit::new(EXIT_CANT_CREATE, "cantcreate", "A file of the evidence cannot be written."),
        Exit::new(EXIT_REFUSED, "refused", "The evidence does not hold. Each refusal has one line."),
        Exit::new(EXIT_CONFIG, "config", "The manifest cannot be used, or the directory of a run is not empty."),
    ];
    let mark = pod_manual::facts::Var::sets(
        &[crate::MARK_VARIABLE],
        "A random mark of one trial, on each process of the trial. pod-trial finds a process that stays by its mark.",
    );
    let marks = pod_manual::facts::VarGroup { name: "The trial".to_string(), vars: vec![mark] };
    pod_manual::Facts { variables: vec![marks, pod_manual::pager::variables()], exits, ..pod_manual::Facts::default() }
}

/// The paragraphs of DESCRIPTION.
const DESCRIPTION: &[&str] = &[
    "pod-trial runs a measurement from a manifest, and checks the evidence of a measurement again.",
    "The manifest is JSON. It gives the cases, the argv of each case and the runs. It also gives the time limit, the byte limit of the output and the metric of work. Failure markers and oracle groups are optional.",
    "A trial command writes its metrics on stdout, one line for each: metric NAME VALUE. A case of an oracle group also writes one line: checksum VALUE.",
    "pod-trial run writes the command of each trial before the trial starts. Each process runs in its own process group. At the time limit, pod-trial kills the group. It keeps the output up to the byte limit.",
    "These faults fail a trial: a failed setup command, an exit that is not 0, a signal, the time limit and the byte limit.",
    "These faults also fail a trial: a failed cleanup command, a process that stays, a failure marker and a metric that is not finite.",
    "A trial with no work also fails, and a trial of an oracle group with no checksum.",
    "pod-trial check reads the manifest and the directory. It parses each metric again from the stored output, judges each trial again, and computes each cell from all the trials.",
    "It refuses a summary that the raw files do not give. The summary holds the SHA-256 of the manifest and of each other file. A check against another manifest fails.",
];

fn s(t: &str) -> String {
    t.to_string()
}

/// The manual of the command tree `cmd`, the parser of `pod-trial`.
pub fn manual(cmd: clap::Command) -> Manual {
    let mut m = pod_manual::clap::read(cmd).with_help_flags();
    m.version = env!("CARGO_PKG_VERSION").to_string();
    // The date of the page: the time of a reproducible build, else none.
    let epoch = option_env!("SOURCE_DATE_EPOCH").and_then(|s| s.trim().parse().ok());
    m.date = epoch.map(pod_manual::model::date_of).unwrap_or_default();
    m.description = DESCRIPTION.iter().map(|p| s(p)).collect();
    m.facts = facts();
    let example = |command: &str, meaning: &str| Example { command: s(command), meaning: s(meaning) };
    m.examples = vec![
        example(
            "pod-trial run rung.json evidence",
            "Run the measurement of rung.json into the new directory evidence.",
        ),
        example(
            "pod-trial check rung.json evidence",
            "Check the evidence in the directory evidence against rung.json.",
        ),
        example("pod-trial man --no-pager check", "Write the section of pod-trial check, with no pager."),
    ];
    m.see_also = vec![s("https://github.com/PodUtils/podcrates")];
    if let Some(root) = m.commands.iter_mut().find(|c| c.path.is_empty()) {
        root.lead = vec![
            example("pod-trial run MANIFEST DIR", "Run a measurement."),
            example("pod-trial check MANIFEST DIR", "Check the evidence of a measurement."),
            example("pod-trial man", "Read the manual."),
        ];
        let group =
            |title: &str, words: &[&str]| Group { title: s(title), commands: words.iter().map(|w| s(w)).collect() };
        root.groups = vec![
            group("Measure", &["run"]),
            group("Check the evidence", &["check"]),
            group("Read the manual", &["man"]),
        ];
    }
    m
}

/// The documents of `llms.txt`. Their text is not in the binary.
pub fn docs() -> Vec<pod_manual::llms::Doc> {
    vec![pod_manual::llms::Doc {
        path: s("README.md"),
        meaning: s("The manifest, the records, the runner, the validator and the command line of pod-trial."),
        body: String::new(),
    }]
}

/// The base of the links of `llms.txt`.
pub const DOCS_BASE: &str = "https://github.com/PodUtils/podcrates/blob/main/crates/pod-trial/";
