//! `pod-release`: the verifier of a release directory on the command line,
//! for the CI of a product and for an installer.

use std::io::Write;
use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};
use pod_release::cli::{EXIT_OK, EXIT_USAGE, code, line};
use pod_release::index::{self, Index};
use pod_release::sigstore::GITHUB_ISSUER;
use pod_release::verify::{self, SUMS, Which};
use pod_release::{Error, Identity, Roots, Sums};

/// A line on the standard output. A closed pipe (`pod-release index | head`)
/// ends the output, not the process with a panic.
macro_rules! out {
    ($($t:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

/// Verify a release of a product of PodUtils in a directory: the signature
/// of SHA256SUMS, each file and the release index.
// The help and the manual come from the model of pod-manual: the parser of
// clap gives no help of its own.
#[derive(Parser)]
#[command(name = "pod-release", version, disable_help_flag = true, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
#[command(defer = true)]
enum Cmd {
    /// Verify the signature of SHA256SUMS, then each file, then the release
    /// index.
    #[command(group(clap::ArgGroup::new("signer").required(true).args(["repo", "identity"])))]
    #[command(group(clap::ArgGroup::new("at").args(["tag", "branch"])))]
    Verify {
        /// The repository of the release on GitHub, as OWNER/REPO. The
        /// signer is its release workflow at the tag or at the branch.
        #[arg(long, value_name = "OWNER/REPO", requires = "at")]
        repo: Option<String>,
        /// The tag of the release, as v0.77.0.
        #[arg(long, value_name = "TAG", requires = "repo", conflicts_with = "identity")]
        tag: Option<String>,
        /// The branch of the release workflow, as main, when the workflow
        /// signs on a branch and not on a tag. Each release of the branch
        /// has the same signer: give --commit, or make sure that the files
        /// are of the release that you want. The release index of a branch
        /// signer needs --commit.
        #[arg(long, value_name = "BRANCH", requires = "repo", conflicts_with = "identity")]
        branch: Option<String>,
        /// The start of the commit of the release, 7 to 40 lowercase hex
        /// digits. The certificate of the signer must name a commit that
        /// starts with it. A tag of podos ends with it.
        #[arg(long, value_name = "HEX")]
        commit: Option<String>,
        /// The file name of the release workflow in .github/workflows.
        #[arg(long, value_name = "FILE", conflicts_with = "identity", default_value = "release.yml")]
        workflow: String,
        /// The URI that the certificate of the signer must name. Use it in
        /// place of --repo and --tag.
        #[arg(long, value_name = "URI")]
        identity: Option<String>,
        /// The issuer of the OIDC token of the signer.
        #[arg(long, value_name = "URL", conflicts_with = "repo", default_value = GITHUB_ISSUER)]
        issuer: String,
        #[command(flatten)]
        files: Files,
    },
    /// Check each file and the release index against SHA256SUMS, with no
    /// signature: the check of a dry run.
    Sums {
        #[command(flatten)]
        files: Files,
    },
    /// Read a release index, and write one line for each file: its name,
    /// its target, its size and its SHA-256.
    Index {
        /// Write only the files of this target triple. A target with no file
        /// gives exit 66.
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,
        /// The release index, release-index.json.
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
    /// The manual: each command, exit code and variable. A pager shows it
    /// on a terminal.
    Man {
        /// Write the text with no pager, also on a terminal.
        #[arg(long)]
        no_pager: bool,
        /// Write the manual as a man(7) page.
        #[arg(long, conflicts_with = "json")]
        roff: bool,
        /// Write the manual as one JSON object.
        #[arg(long)]
        json: bool,
        /// One section: a command, a topic, a table of facts.
        #[arg(value_name = "SECTION")]
        section: Vec<String>,
    },
}

// The directory and the files of a check.
#[derive(clap::Args)]
struct Files {
    /// Each file of SHA256SUMS must be in the directory.
    #[arg(long, conflicts_with = "file")]
    all: bool,
    /// The directory that holds SHA256SUMS and the files.
    #[arg(value_name = "DIR")]
    dir: PathBuf,
    /// Check only these files of the directory, and the index when the
    /// directory holds it. Each must be in SHA256SUMS.
    #[arg(value_name = "FILE")]
    file: Vec<String>,
}

impl Files {
    fn which(&self) -> Which<'_> {
        match (self.all, self.file.is_empty()) {
            (true, _) => Which::All,
            (false, true) => Which::Present,
            (false, false) => Which::Named(&self.file),
        }
    }
}

/// A branch name of git that a URI can hold: parts of `[A-Za-z0-9._-]`
/// between single `/`, no part that starts with `.` or ends with `.lock`,
/// and no `..`.
fn valid_branch(branch: &str) -> bool {
    (1..=255).contains(&branch.len())
        && !branch.contains("..")
        && branch.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(".lock")
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

/// The signer that the flags of `verify` name, or the text of a usage
/// error.
fn signer(
    repo: Option<String>,
    at: (Option<String>, Option<String>),
    workflow: &str,
    uri: Option<String>,
    issuer: String,
    commit: Option<String>,
) -> Result<Identity, String> {
    use pod_manual::error::fault;
    let who = signer_at(repo, at, workflow, uri, issuer)?;
    match commit {
        None => Ok(who),
        Some(c) if pod_release::sigstore::commit_prefix(&c) => Ok(who.at_commit(&c)),
        Some(c) => Err(fault(
            "--commit",
            &format!("{c:?} is not 7 to 40 lowercase hex digits"),
            "give the start of the commit of the release, as 30d303b",
        )),
    }
}

/// The signer of the repository and its tag or branch, or of the URI.
fn signer_at(
    repo: Option<String>,
    at: (Option<String>, Option<String>),
    workflow: &str,
    uri: Option<String>,
    issuer: String,
) -> Result<Identity, String> {
    use pod_manual::error::fault;
    let https = |flag: &str, text: &str| {
        let ok = text.starts_with("https://") && !text.chars().any(|c| c.is_whitespace() || c.is_control());
        if ok { Ok(()) } else { Err(fault(flag, &format!("{text:?} is not an https:// URI"), "give an https:// URI")) }
    };
    https("--issuer", &issuer)?;
    let (tag, branch) = at;
    match (repo, tag, branch, uri) {
        (Some(repo), tag, branch, None) if tag.is_some() != branch.is_some() => {
            let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
            if !matches!(repo.split_once('/'), Some((owner, name)) if part(owner) && part(name)) {
                return Err(fault(
                    "--repo",
                    &format!("{repo:?} is not OWNER/REPO"),
                    "give the repository as OWNER/REPO",
                ));
            }
            if !index::plain_name(workflow) {
                return Err(fault(
                    "--workflow",
                    &format!("{workflow:?} is not a file name"),
                    "give the file name alone",
                ));
            }
            match (tag, branch) {
                (Some(tag), _) if !pod_release::version::valid_tag(&tag) => {
                    Err(fault("--tag", &format!("{tag:?} is not a tag"), "give the tag of the release, as v0.77.0"))
                }
                (Some(tag), _) => Ok(Identity::github(&repo, workflow, &tag)),
                (_, Some(branch)) if valid_branch(&branch) => Ok(Identity::github_branch(&repo, workflow, &branch)),
                (_, branch) => Err(fault(
                    "--branch",
                    &format!("{:?} is not a branch name", branch.unwrap_or_default()),
                    "give the branch of the release workflow, as main",
                )),
            }
        }
        (None, None, None, Some(uri)) => https("--identity", &uri).map(|()| Identity { uri, issuer, commit: None }),
        _ => Err(fault("verify", "the signer is not given", "give --repo and --tag or --branch, or --identity")),
    }
}

/// The lines of the files that a check read and of the missing files.
fn print_found(files: &[String], missing: &[String], index: Option<&Index>) {
    for name in files {
        match index.filter(|_| name == index::FILE) {
            Some(i) => out!("ok {name} ({} {}, {} files)", i.project, i.version, i.files.len()),
            None => out!("ok {name}"),
        }
    }
    for name in missing {
        out!("missing {name}");
    }
}

fn run(cmd: Cmd) -> Result<(), Error> {
    match cmd {
        Cmd::Verify { repo, tag, branch, commit, workflow, identity, issuer, files } => {
            let who = signer(repo, (tag, branch), &workflow, identity, issuer, commit).map_err(Error::Config)?;
            let checked = verify::verify_files(&files.dir, &who, &Roots::sigstore(), files.which())?;
            print_found(&checked.files, &checked.missing, checked.index.as_ref());
            let at = who.commit.as_ref().map(|c| format!(" at the commit {c}")).unwrap_or_default();
            out!("verified: {checked}; signed by {} of {}{at}", who.uri, who.issuer);
        }
        Cmd::Sums { files } => {
            let bytes = verify::read_file(&files.dir.join(SUMS))?;
            let sums = Sums::parse(&bytes).map_err(Error::Refused)?;
            let found = verify::check_files(&files.dir, &sums, files.which())?;
            print_found(&found.files, &found.missing, found.index.as_ref());
            out!(
                "checked with no signature: {SUMS} {}; {} files checked, {} missing",
                pod_release::hex(&pod_release::sha256(&bytes)),
                found.files.len(),
                found.missing.len()
            );
        }
        Cmd::Index { target, file } => {
            let text = String::from_utf8(verify::read_file(&file)?)
                .map_err(|_| Error::Refused("the release index is not text".into()))?;
            let index = index::read(&text).map_err(Error::Refused)?;
            let files: Vec<_> = index.files.iter().filter(|f| target.is_none() || f.target == target).collect();
            if let (Some(target), true) = (&target, files.is_empty()) {
                return Err(Error::NotFound(format!("the release index names no file of the target {target}")));
            }
            for f in files {
                out!("{} {} {} {}", f.name, f.target.as_deref().unwrap_or("-"), f.size, f.sha256);
            }
        }
        Cmd::Man { .. } => unreachable!("main answers man"),
    }
    Ok(())
}

/// The manual of this binary, as the name of `argv[0]` shows it.
fn manual(argv0: &str) -> pod_manual::Manual {
    pod_release::cli::manual(Cli::command()).named(argv0)
}

fn main() {
    std::process::exit(start());
}

fn start() -> i32 {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let manual = || manual(args.first().map(String::as_str).unwrap_or("pod-release"));
    if let Some(answer) = pod_manual::help::on_request(args.get(1..).unwrap_or(&[]), manual) {
        return match answer {
            Ok(text) => {
                let _ = std::io::stdout().write_all(text.as_bytes());
                EXIT_OK
            }
            Err(e) => {
                eprintln!("{e}");
                EXIT_USAGE
            }
        };
    }
    let cli: Cli = match pod_manual::clap::parse(&mut Cli::command(), std::env::args_os()) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
        }
    };
    if let Cmd::Man { no_pager, roff, json, section } = cli.command {
        let section = (!section.is_empty()).then(|| section.join(" "));
        let req = pod_manual::Request { section, no_pager, roff, json };
        let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr());
        let tty = pod_manual::pager::Tty::probed();
        return match pod_manual::run(&manual(), &req, tty, &mut std::io::stdin().lock(), &mut out, &mut err) {
            Ok(()) => EXIT_OK,
            Err(e) => {
                eprintln!("{e}");
                EXIT_USAGE
            }
        };
    }
    match run(cli.command) {
        Ok(()) => EXIT_OK,
        Err(e) => {
            eprintln!("{}", line(&e));
            code(&e)
        }
    }
}

// The root of a binary keeps its modules beside it: the path names the
// directory of the binary.
#[cfg(test)]
#[path = "pod-release/tests.rs"]
mod tests;
