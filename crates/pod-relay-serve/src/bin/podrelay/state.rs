//! What `podrelay serve` keeps across a restart, by its flags: `--state DIR`
//! keeps the pairs of the reverse road; `--nets WHOM` serves the nets of
//! owners that the relay does not know before (`docs/relay-nets.md`), whose
//! lists and serials need that directory; `--nets-lists N` bounds the lists.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Events, Failure, Stage};
use pod_identity::PublicKey;
use pod_identity::allow::Allowlist;
use pod_relay_serve::ssh::nets::{self, Admits, Limits};
use pod_relay_serve::ssh::state::State;
use pod_relay_serve::ssh::{Ssh, now_ms};

use super::args::Flags;

/// How often the lists that are due go.
const TIDY: Duration = Duration::from_secs(3600);

fn usage(why: &str) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why.to_string())
}

fn config(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

/// The flags that do not go together, each a usage error (64).
pub fn check(flags: &Flags, ssh_on: bool) -> Result<(), Failure> {
    if (flags.state.is_some() || flags.nets.is_some()) && !ssh_on {
        return Err(usage("--state and --nets go with --forward-secret: the ssh road has the pairs"));
    }
    if flags.nets.is_some() && flags.state.is_none() {
        return Err(usage("--nets needs --state DIR: the serial of each list must survive a restart"));
    }
    if flags.nets.is_some() && flags.names.iter().all(|name| name.trim().is_empty()) {
        return Err(usage("--nets needs --name: the proof of a member names this relay"));
    }
    if flags.nets_lists.is_some() && flags.nets.is_none() {
        return Err(usage("--nets-lists goes with --nets"));
    }
    if flags.nets.is_some() && flags.cover.is_some() {
        return Err(usage("--nets does not go with --cover: a member of a net carries no credential of the cover"));
    }
    Ok(())
}

/// Read the state of the flags into `ssh`, whose limits are set and whose
/// pairs have no socket yet. The words of the first line, after a comma.
pub fn install(flags: &Flags, ssh: &mut Ssh, events: Arc<dyn Events>) -> Result<String, Failure> {
    let Some(dir) = &flags.state else { return Ok(String::new()) };
    let served = match &flags.nets {
        None => None,
        Some(whom) => {
            let default = Limits::default();
            let lists = flags.nets_lists.map_or(default.lists, |lists| lists as usize);
            Some((Limits { lists, ..default }, admits(whom)?))
        }
    };
    let state = State::open(dir, events).map_err(|why| config(format!("--state {why}")))?;
    let read = state.read(ssh.pairs.session_bytes(), served, now_ms());
    let (mut pairs, held) = read.map_err(|why| config(format!("--state {why}")))?;
    // The queues of the flags, under the ceiling of the daemon.
    pairs.queues = ssh.pairs.queues.clone();
    let mut words = format!(", the pairs kept in {} ({} now)", dir.display(), pairs.len());
    if let (Some(held), Some(whom)) = (&held, &flags.nets) {
        let (lists, floors) = held.counts();
        words.push_str(&format!(", the nets of {whom} ({lists} lists and {floors} serials with no list)"));
    }
    (ssh.pairs, ssh.nets) = (Arc::new(pairs), held);
    Ok(words)
}

/// The owners of `--nets WHOM`: none for anyone; else the keys of a file,
/// read again for each new list and each hour. A file that cannot be read, or
/// that holds no key, stops the start; later it takes no new list and drops
/// none, as an editor empties a file before it writes it.
fn admits(whom: &str) -> Result<Option<Admits>, Failure> {
    if whom == "anyone" {
        return Ok(None);
    }
    let Some(file) = whom.strip_prefix("keys:").filter(|file| !file.is_empty() && !file.contains("://")) else {
        return Err(usage("--nets takes anyone, or keys:FILE with the keys of the owners"));
    };
    let file = Path::new(file).to_path_buf();
    owners(&file).map_err(|why| config(format!("--nets keys: {why}")))?;
    Ok(Some(Arc::new(move |owner: &[u8; 32]| owners(&file).map(|list| list.admits(&PublicKey(*owner))))))
}

/// The owners of `file`, one at least.
fn owners(file: &Path) -> Result<Allowlist, String> {
    let list = Allowlist::read(file)?;
    if list.is_empty() {
        return Err(format!("{}: it holds no key", file.display()));
    }
    Ok(list)
}

/// Drop the lists that are due now, and again each hour.
pub fn keep_tidy(ssh: Arc<Ssh>) {
    if ssh.nets.is_none() {
        return;
    }
    tokio::spawn(async move {
        let mut hours = tokio::time::interval(TIDY);
        loop {
            hours.tick().await;
            let ssh = ssh.clone();
            let _ = tokio::task::spawn_blocking(move || nets::tidy(&ssh)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory as _, FromArgMatches as _};

    use super::*;

    fn flags(line: &str) -> Flags {
        let argv = format!("podrelay serve --name relay.test --acme {line}");
        let matches = crate::Cli::command().try_get_matches_from(argv.split(' ')).expect("the words parse");
        match crate::Cli::from_arg_matches(&matches).expect("the words parse").command {
            crate::Cmd::Serve { flags } => flags,
            _ => panic!("not serve"),
        }
    }

    #[test]
    fn the_flags_that_do_not_go_together_are_refused() {
        for (line, ssh_on, says) in [
            ("--state /s", false, "go with --forward-secret"),
            ("--nets anyone", true, "--nets needs --state"),
            ("--state /s --nets-lists 5", true, "--nets-lists goes with --nets"),
            ("--state /s --nets anyone --cover /c", true, "does not go with --cover"),
        ] {
            let failed = check(&flags(line), ssh_on).expect_err(line);
            assert!(failed.class == Class::Usage && failed.to_string().contains(says), "{line}: {failed}");
        }
        let mut unnamed = flags("--state /s --nets anyone");
        unnamed.names.clear();
        assert!(check(&unnamed, true).is_err_and(|failed| failed.to_string().contains("--nets needs --name")));
        assert!(check(&flags("--state /s --nets anyone --nets-lists 5"), true).is_ok());
        assert!(check(&flags("--state /s"), true).is_ok() && check(&flags("--no-cover"), false).is_ok());
    }

    #[test]
    fn the_owners_are_anyone_or_the_keys_of_a_file() {
        assert!(matches!(admits("anyone"), Ok(None)));
        for (whom, class) in [
            ("someone", Class::Usage),
            ("keys:", Class::Usage),
            ("keys:https://keys.test/a", Class::Usage),
            ("keys:/does/not/exist", Class::Config),
        ] {
            assert_eq!(admits(whom).err().map(|failed| failed.class), Some(class), "{whom}");
        }
    }

    /// A file that an editor emptied names nobody, and drops nobody.
    #[test]
    fn a_file_with_no_key_is_no_list_of_owners() {
        let dir = std::env::temp_dir().join(format!("podrelay-nets-owners-{}", std::process::id()));
        pod_core::files::private_dir(&dir).unwrap();
        let file = dir.join("owners");
        let key = PublicKey([0x21; 32]);
        std::fs::write(&file, format!("{}\n", key.fingerprint())).unwrap();
        let admits = admits(&format!("keys:{}", file.display())).unwrap().expect("a file of owners");
        assert_eq!((admits(&key.0), admits(&[0x22; 32])), (Ok(true), Ok(false)));
        std::fs::write(&file, "").unwrap();
        assert!(admits(&key.0).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The pairs of a directory have the queues that the flags made, with
    /// their ceiling.
    #[test]
    fn the_pairs_of_a_state_have_the_queues_of_the_flags() {
        let dir = std::env::temp_dir().join(format!("podrelay-state-queues-{}", std::process::id()));
        let mut ssh = Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).expect("random bytes");
        let given = flags(&format!("--reverse-queue-mib 2 --memory-ceiling 64 --state {}", dir.display()));
        given.limits.put(&mut ssh, given.ceiling()).unwrap();
        let queues = ssh.pairs.queues.clone();
        install(&given, &mut ssh, Arc::new(pod_core::NoEvents)).unwrap();
        assert_eq!(ssh.pairs.queues.one(), 2 << 20);
        assert!(Arc::ptr_eq(&queues, &ssh.pairs.queues), "the bound of the sum is that of the ceiling");
        drop(ssh);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The unit writes each flag again, so that a restart serves the same.
    #[test]
    fn the_words_of_the_unit_have_the_flags() {
        let given = flags("--state /srv/state --nets keys:/etc/podrelay/owners --nets-lists 9");
        let words = given.words().join(" ");
        assert!(words.contains("--state /srv/state --nets keys:/etc/podrelay/owners --nets-lists 9"), "{words}");
        assert_eq!(given.state_paths().last().map(|path| path.display().to_string()).as_deref(), Some("/srv/state"));
    }
}
