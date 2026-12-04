//! The runner: each case and run of a manifest, into a directory of
//! evidence.
//!
//! The order is run 1 of each case, then run 2 of each case, and so on: a
//! drift of the host spreads over each case. For each trial, the runner
//!
//! 1. writes and syncs the command record, before any process starts;
//! 2. runs each setup command; the first that fails stops the setup, and
//!    the trial command does not start;
//! 3. runs the trial command, and stores its stdout and stderr;
//! 4. runs each cleanup command;
//! 5. finds and kills each process that stays (`leftover`);
//! 6. judges the trial (`judge::judge`) and writes its record.
//!
//! Each process runs in its own process group with the time limit of the
//! manifest; the runner kills the group at the limit. The processes of one
//! trial share a random mark in their environment, so that a process that
//! leaves its group is found. A setup command that starts a service for the
//! trial closes its own output; a cleanup command stops the service.

use std::path::Path;

use crate::Error;
use crate::manifest::Manifest;
use crate::record::Summary;
#[cfg(unix)]
use {
    crate::evidence::{self, Files},
    crate::record::{COMMAND_SCHEMA, COMMANDS, Command, Output, SUMMARY, TRIAL_SCHEMA, TRIALS, Trial},
    std::io::Write,
};

/// Run the manifest of the bytes `manifest`, and write the evidence into the
/// new or empty directory `out`. The summary that it wrote.
pub fn run(manifest: &[u8], out: &Path) -> Result<Summary, Error> {
    let m = Manifest::parse(manifest)?;
    #[cfg(unix)]
    {
        Runner::start(out)?.all(manifest, &m)
    }
    #[cfg(not(unix))]
    {
        let _ = (m, out);
        Err(Error::Unavailable("the runner needs a Unix host: a process group and its signal".into()))
    }
}

/// The files of a run while it runs.
#[cfg(unix)]
struct Runner<'a> {
    out: &'a Path,
    commands: std::fs::File,
    trials: std::fs::File,
    files: Files,
}

#[cfg(unix)]
impl<'a> Runner<'a> {
    fn start(out: &'a Path) -> Result<Runner<'a>, Error> {
        let cant = |p: &Path, e: std::io::Error| Error::CantWrite(pod_core::text::file_words(p, &e));
        std::fs::create_dir_all(out.join("out")).map_err(|e| cant(out, e))?;
        let used = std::fs::read_dir(out).map_err(|e| cant(out, e))?.flatten().any(|e| e.file_name() != "out")
            || std::fs::read_dir(out.join("out")).map_err(|e| cant(out, e))?.next().is_some();
        if used {
            return Err(Error::Config(format!("{}: the directory of the evidence is not empty", out.display())));
        }
        let new = |name: &str| {
            let path = out.join(name);
            std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| cant(&path, e))
        };
        Ok(Runner { out, commands: new(COMMANDS)?, trials: new(TRIALS)?, files: Files::new() })
    }

    fn all(mut self, manifest: &[u8], m: &Manifest) -> Result<Summary, Error> {
        let mut trials = Vec::new();
        for run in 1..=m.runs {
            for case in m.cases.iter().filter(|c| c.runs()) {
                trials.push(self.one(m, &case.id, run)?);
            }
        }
        for name in [COMMANDS, TRIALS] {
            let path = self.out.join(name);
            let bytes = std::fs::read(&path).map_err(|e| Error::Unavailable(pod_core::text::file_words(&path, &e)))?;
            self.files.insert(name.to_string(), bytes);
        }
        let summary = evidence::seal(manifest, m, &self.files, &trials);
        self.write(SUMMARY, &evidence::summary_bytes(&summary))?;
        Ok(summary)
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        let path = self.out.join(name);
        std::fs::write(&path, bytes).map_err(|e| Error::CantWrite(pod_core::text::file_words(&path, &e)))?;
        self.files.insert(name.to_string(), bytes.to_vec());
        Ok(())
    }

    fn line(file: &mut std::fs::File, path: &Path, value: &impl serde::Serialize) -> Result<(), Error> {
        let cant = |e: std::io::Error| Error::CantWrite(pod_core::text::file_words(path, &e));
        let mut bytes = serde_json::to_vec(value).map_err(|e| Error::CantWrite(e.to_string()))?;
        bytes.push(b'\n');
        file.write_all(&bytes).map_err(cant)?;
        file.sync_data().map_err(cant)
    }

    fn one(&mut self, m: &Manifest, id: &str, run: u32) -> Result<Trial, Error> {
        use crate::spawn;
        let case = m.case(id).ok_or_else(|| Error::Config(format!("no case {id}")))?;
        let command = Command { schema: COMMAND_SCHEMA.into(), case: id.into(), run, argv: case.argv.clone() };
        Self::line(&mut self.commands, &self.out.join(COMMANDS), &command)?;
        let mark = format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>());
        let limit = std::time::Duration::from_millis(m.timeout_ms);
        let mut pgids = Vec::new();
        let mut setup = Vec::new();
        for argv in &case.setup {
            let ran = spawn::run(argv, limit, m.output_limit, &mark);
            pgids.extend(ran.pgid);
            let ok = ran.step.ok();
            setup.push(ran.step);
            if !ok {
                break;
            }
        }
        let main = setup.iter().all(|s| s.ok()).then(|| spawn::run(&case.argv, limit, m.output_limit, &mark));
        let mut cleanup = Vec::new();
        for argv in &case.cleanup {
            let ran = spawn::run(argv, limit, m.output_limit, &mark);
            pgids.extend(ran.pgid);
            cleanup.push(ran.step);
        }
        let (step, stdout, stderr, held) = match main {
            Some(ran) => {
                pgids.extend(ran.pgid);
                (Some(ran.step), ran.stdout, ran.stderr, ran.held)
            }
            None => (None, spawn::Kept::default(), spawn::Kept::default(), false),
        };
        let leftover = spawn::sweep(&pgids, &mark).max(u32::from(held));
        let stdout = self.output(crate::record::stdout_file(id, run), stdout)?;
        let stderr = self.output(crate::record::stderr_file(id, run), stderr)?;
        let mut trial = Trial {
            schema: TRIAL_SCHEMA.into(),
            case: id.into(),
            run,
            argv: case.argv.clone(),
            setup,
            trial: step,
            cleanup,
            stdout,
            stderr,
            leftover,
            metrics: Default::default(),
            checksum: None,
            ok: false,
            reason: None,
        };
        let (out, err) = (&self.files[&trial.stdout.file], &self.files[&trial.stderr.file]);
        let parsed = crate::judge::parse(out);
        trial.reason = crate::judge::judge(m, &trial, out, err);
        trial.ok = trial.reason.is_none();
        (trial.metrics, trial.checksum) = (parsed.metrics, parsed.checksum);
        Self::line(&mut self.trials, &self.out.join(TRIALS), &trial)?;
        Ok(trial)
    }

    fn output(&mut self, file: String, kept: crate::spawn::Kept) -> Result<Output, Error> {
        let out = Output {
            sha256: crate::sha256_hex(&kept.bytes),
            bytes: kept.bytes.len() as u64,
            truncated: kept.truncated,
            file: file.clone(),
        };
        self.write(&file, &kept.bytes)?;
        Ok(out)
    }
}
