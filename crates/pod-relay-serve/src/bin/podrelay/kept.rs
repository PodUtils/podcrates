//! What the ssh road of `podrelay serve` keeps, and the names it sends on:
//! podssh's `--pairs FILE` (the pairs of the reverse road across a
//! restart), `--quota MIB` and `--usage FILE` (the counts of each key that
//! mints), and `--publish NAME=PAIR` (a name whose TLS goes to the node of
//! a pair). Each file is private, and each write is an atomic replace. A
//! directory that cannot take a file stops the start (78), as the first
//! write would fail later with no word at the start.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_core::files::{Commit, replace_private};
use pod_core::{Class, Event, Events, Failure, Stage};
use pod_relay_core::ssh::pairs::{self as table, Keep};
use pod_relay_core::ssh::published::Published;
use pod_relay_core::ssh::usage::{self, Usage, quota_words};
use pod_relay_serve::ssh::reverse::{Pairs, link};
use pod_relay_serve::ssh::{EVENT, Mint, now_ms};

/// The largest `--quota`, in MiB: 16 TiB a day.
const QUOTA_MOST: u64 = 16 << 20;

/// The flags of the files of the ssh road and of its published names.
#[derive(clap::Args, Debug, Clone)]
pub struct Kept {
    /// Keep the pairs of the reverse road in FILE, of mode 0600, so that
    /// they outlive a restart. The file holds the digests of the tokens,
    /// never a token.
    #[arg(long, value_name = "FILE")]
    pub pairs: Option<PathBuf>,
    /// The budget of each key for a day (UTC), in MiB, both ways together,
    /// from 1 to 16777216. It goes with --mint keys or net. A key that spent
    /// it gets 403 before its target is dialed, until the next day.
    #[arg(long, value_name = "MIB", value_parser = clap::value_parser!(u64).range(1..=QUOTA_MOST))]
    pub quota: Option<u64>,
    /// Keep the counts of each key of today and of the day before in FILE,
    /// of mode 0600. The file is written each 2 s while a count moved. It
    /// goes with --mint keys or net. At SIGHUP, the counts go to the error
    /// output.
    #[arg(long, value_name = "FILE")]
    pub usage: Option<PathBuf>,
    /// Send each TLS connection whose ClientHello names NAME to the node of
    /// PAIR, a pair of this host, before the TLS of the daemon: the TLS of
    /// the node answers. Give one flag for each name.
    #[arg(long = "publish", value_name = "NAME=PAIR")]
    pub publish: Vec<String>,
}

fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why.into())
}

fn usage_error(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why.into())
}

impl Kept {
    /// The first flag that was given: each goes with the ssh road.
    pub fn given(&self) -> Option<&'static str> {
        let given = [
            (self.pairs.is_some(), "pairs"),
            (self.quota.is_some(), "quota"),
            (self.usage.is_some(), "usage"),
            (!self.publish.is_empty(), "publish"),
        ];
        given.into_iter().find(|(on, _)| *on).map(|(_, name)| name)
    }

    /// The words of `serve` that give these flags again.
    pub fn words(&self, out: &mut Vec<String>) {
        let mut flag = |name: &str, value: String| out.extend([format!("--{name}"), value]);
        for (name, file) in [("pairs", &self.pairs), ("usage", &self.usage)] {
            if let Some(file) = file {
                flag(name, file.display().to_string());
            }
        }
        if let Some(quota) = self.quota {
            flag("quota", quota.to_string());
        }
        for row in &self.publish {
            flag("publish", row.clone());
        }
    }

    /// The directories where the daemon replaces a file.
    pub fn dirs(&self) -> Vec<&Path> {
        [&self.pairs, &self.usage].into_iter().flatten().map(|file| dir_of(file)).collect()
    }
}

/// The directory of `file`: `.` for a bare name.
pub fn dir_of(file: &Path) -> &Path {
    match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Whether the directory of `file`, the file of `flag`, takes a new file:
/// it is a directory, and a new file of a random name is made in it and
/// removed at once. The file itself is no directory.
fn writable(flag: &str, file: &Path) -> Result<(), Failure> {
    let fault = |why: String| config(format!("--{flag} {}: {why}", file.display()));
    let dir = dir_of(file);
    match std::fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(fault(format!("{} is not a directory", dir.display()))),
        Err(e) => return Err(fault(pod_core::text::file_words(dir, &e))),
    }
    if file.is_dir() {
        return Err(fault("a directory, where the daemon keeps one file".to_string()));
    }
    let mut random = [0u8; 8];
    OsEntropy.fill(&mut random).map_err(|e| fault(e.to_string()))?;
    let probe = dir.join(format!(".podrelay-probe-{:016x}", u64::from_le_bytes(random)));
    match pod_core::files::create_new_private(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(fault(format!("{} cannot be written: {}", dir.display(), pod_core::text::io_words(&e)))),
    }
}

/// The text of `file` of the run before, at most `most` bytes, private to
/// this user; none where there is no file, the first run.
fn read_kept(file: &Path, most: u64) -> Result<Option<String>, Failure> {
    match std::fs::symlink_metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => pod_core::files::read_private_up_to(file, most).map(Some).map_err(config),
    }
}

/// Replace `file` with `body`, of mode 0600: a note where the write is in
/// place but not proved on disk.
fn write(file: &Path, body: &[u8]) -> Result<Option<String>, String> {
    match replace_private(file, body, 0o600, false) {
        Ok(Commit::Durable) => Ok(None),
        Ok(commit) => {
            let why = commit.unconfirmed().map(pod_core::text::io_words).unwrap_or_default();
            Ok(Some(format!("{}: the write is in place, but not proved on disk: {why}", file.display())))
        }
        Err(e) => Err(format!("{}: {}", file.display(), pod_core::text::io_words(&e))),
    }
}

/// The pairs of `file`, which keeps each change from now on, and their
/// words for the first line, after a comma.
pub fn pairs(file: &Path) -> Result<(Pairs, String), Failure> {
    writable("pairs", file)?;
    let kept = read_kept(file, table::FILE_MOST)?;
    let path = file.to_path_buf();
    let keep: Keep = Arc::new(move |body: &[u8]| write(&path, body).map(drop));
    let random = link::system();
    let shown = file.display().to_string();
    let opened = table::Pairs::open(random.clone(), kept.as_deref(), keep, &shown, now_ms()).map_err(config)?;
    let n = opened.len();
    let words = format!(", its pairs kept in {shown} ({n} now)");
    Ok((Pairs::of(opened, random), words))
}

/// The counts of each key that `kept` asks for, for whom `mint` mints, and
/// their words for the first line, after a comma. A quota or a file of
/// counts for a road that mints for no key is a usage error (64).
pub fn counts(kept: &Kept, mint: &Mint, events: &Arc<dyn Events>) -> Result<(Usage, String), Failure> {
    let given = [(kept.quota.is_some(), "--quota"), (kept.usage.is_some(), "--usage")];
    if let Some((_, flag)) = given.iter().find(|(on, _)| *on)
        && !mint.keyed()
    {
        let why = "counts the keys that mint, and this host mints for none: give --mint keys:FILE or net";
        return Err(usage_error(format!("{flag} {why}")));
    }
    let text = match &kept.usage {
        Some(file) => {
            writable("usage", file)?;
            read_kept(file, usage::FILE_MOST)?
        }
        None => None,
    };
    let quota = kept.quota.map(|mib| mib << 20);
    let shown = kept.usage.as_ref().map(|f| f.display().to_string()).unwrap_or_default();
    let counts = Usage::open_on(quota, text.as_deref(), &shown, Arc::new(now_ms)).map_err(config)?;
    let told = events.clone();
    counts.say_to(Arc::new(move |line: &str| told.event(Event::info(EVENT, line.to_string()))));
    let budget = quota.map(|q| format!(", a quota of {} a day for each key", quota_words(q))).unwrap_or_default();
    let file = match &kept.usage {
        Some(_) => {
            let n = counts.keys();
            format!(", the counts of each key kept in {shown} ({n} key{} now)", if n == 1 { "" } else { "s" })
        }
        None => String::new(),
    };
    Ok((counts, format!("{budget}{file}")))
}

/// Write the counts to `file` each [`usage::WRITE_EVERY_MS`] while a count
/// moved; at SIGHUP, say each key's totals. It runs until it is aborted.
pub async fn keep(counts: Usage, file: Option<PathBuf>) {
    let every = Duration::from_millis(usage::WRITE_EVERY_MS);
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    #[cfg(unix)]
    let mut hangup = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok();
    let mut failing = false;
    loop {
        #[cfg(unix)]
        let hung = async {
            match hangup.as_mut() {
                Some(signal) => signal.recv().await,
                None => std::future::pending().await,
            }
        };
        #[cfg(not(unix))]
        let hung = std::future::pending::<Option<()>>();
        tokio::select! {
            _ = tick.tick() => {
                if let Some(file) = &file {
                    counts.keep_step(&mut failing, |body| write(file, body));
                }
            }
            Some(()) = hung => {
                for line in counts.lines() {
                    eprintln!("podrelay: {line}");
                }
            }
        }
    }
}

/// The last write of the counts, at the stop: the counts of the last
/// seconds are not lost.
pub fn last(counts: &Usage, file: Option<&Path>) {
    if let Some(file) = file {
        let mut failing = false;
        counts.keep_step(&mut failing, |body| write(file, body));
    }
}

/// The table of `rows`, each `--publish NAME=PAIR`, and its words for the
/// first line, after a comma. A name of `names`, each `--name`, is this
/// host's own, which its certificate serves: it is refused (64).
pub fn published(rows: &[String], names: &[String]) -> Result<(Arc<Published>, String), Failure> {
    let table = pod_relay_serve::ssh::published::table(rows).map_err(|why| usage_error(format!("--publish {why}")))?;
    if let Some(name) = names.iter().find(|name| table.holds(name)) {
        return Err(usage_error(format!(
            "--publish {name}: a name of --name is this host's own, which its certificate serves; publish another \
             name"
        )));
    }
    if table.is_empty() {
        return Ok((Arc::new(table), String::new()));
    }
    let each: Vec<String> = table.rows().map(|(name, pair)| format!("{name} to the node of {pair}")).collect();
    let words = format!(
        ", TLS by its name before the daemon's own: {} (the TLS of the node answers; the daemon reads the name, \
         never the bytes)",
        each.join(", ")
    );
    Ok((Arc::new(table), words))
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
