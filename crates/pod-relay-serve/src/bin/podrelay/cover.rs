//! `podrelay serve --cover DIR` (podssh #225, T-764 to T-767): the static
//! site of the daemon's names, its `Server` value, the operator's issuer key
//! of the credentials, and the owner's control socket where the documents
//! and the probes go. The names of the cover are the names of `--name`, the
//! first one first. The tree, its routing and its 404 are `pod-cover`'s,
//! which the ssh road serves (`pod_relay_serve::ssh::cover`); this module
//! reads the flags.

use std::path::Path;
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
use pod_cover::{Script, Site, wire};
use pod_relay_serve::ssh::control::Control;
use pod_relay_serve::ssh::cover::{Cover, Issuer};

use super::args::Flags;

fn usage(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why.into())
}

fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why.into())
}

/// The flags of the cover with no `--cover`, and the roads that a cover
/// cannot hide, are each a usage error (64).
pub fn check(flags: &Flags, ssh_on: bool, other_roads: bool) -> Result<(), Failure> {
    if flags.cover.is_none() {
        if flags.cover_server.is_some() {
            return Err(usage("--cover-server goes with --cover DIR"));
        }
        if flags.control_socket.is_some() {
            return Err(usage("--control-socket goes with --cover DIR, whose documents it serves"));
        }
        if flags.cover_script.is_some() {
            return Err(usage("--cover-script goes with --cover DIR"));
        }
        if flags.cover_issuer_key.is_some() || flags.cover_issuer_public.is_some() {
            return Err(usage("--cover-issuer-key and --cover-issuer-public go with --cover DIR"));
        }
        return Ok(());
    }
    if flags.control_socket.is_none() {
        return Err(usage(
            "--cover needs --control-socket PATH: the documents and the probes leave the public listener for it",
        ));
    }
    if flags.sshd.is_some() {
        return Err(usage(
            "--sshd does not go with --cover: an SSH client of this port would name the relay that the cover hides",
        ));
    }
    if !ssh_on {
        return Err(usage("--cover goes with --forward-secret: the cover hides the ssh relay"));
    }
    if other_roads {
        return Err(usage(
            "--cover hides the ssh relay alone: a DERP or iroh client carries no credential, so drop the DERP and \
             iroh roads",
        ));
    }
    Ok(())
}

/// Whether the leaf of the daemon's certificate, which the flag `given`
/// gave, is one that a cover can show (podssh's T-768). A wildcard leaf
/// and a leaf with no DNS name are refused with or without `--cover` (78):
/// each name of a deployment is its own decision. Under `--cover`, the leaf
/// must hold each `--name`, which the cover answers, and a certificate that
/// is not held yet is no cover at all, which fails closed.
pub fn hygiene(
    given: &str,
    leaf: Option<&pod_acme::certs::Leaf>,
    names: &[String],
    cover: bool,
) -> Result<(), Failure> {
    const WAY: &str = "give a leaf of the names of --name, with no wildcard";
    let Some(leaf) = leaf else {
        let why = "--cover needs the certificate of its names now: the certificate of --acme is not held yet, so \
                   start once without --cover, or give --cert and --key";
        return if cover { Err(config(why)) } else { Ok(()) };
    };
    if let Some(name) = leaf.names.iter().find(|name| name.contains('*')) {
        return Err(config(format!("{given}: the certificate names the wildcard {name}: {WAY}")));
    }
    if leaf.names.is_empty() {
        return Err(config(format!("{given}: the certificate names no DNS name: {WAY}")));
    }
    if cover
        && let Some(name) = names.iter().find(|name| !leaf.names.iter().any(|held| held.eq_ignore_ascii_case(name)))
    {
        return Err(config(format!(
            "{given}: the certificate names {}, not the --name {name} that the cover answers: {WAY}",
            leaf.names.join(", ")
        )));
    }
    Ok(())
}

/// The script at `path`, read now: a missing script, one with no date, one
/// with no cover version and one with no split policy are each a refusal
/// (78), as podnet#491's SCRIPT-2 and SCRIPT-3 say.
pub fn script(path: &Path) -> Result<Script, Failure> {
    Script::load(path).map_err(|why| config(format!("--cover-script {}: {why}", path.display())))
}

/// The operator key of the cover: the secret in `key`, the public key that
/// the road pins in `public`, both in hexadecimal. A road with neither makes
/// a key for this run. A public key that is not the secret's is refused by
/// fingerprint, without showing the secret.
pub fn issuer(key: Option<&Path>, public: Option<&str>) -> Result<Issuer, Failure> {
    let pinned = public
        .map(wire::parse_verifying_key)
        .transpose()
        .map_err(|why| usage(format!("--cover-issuer-public: {why}")))?;
    let Some(path) = key else {
        return match pinned {
            Some(pinned) => Ok(Issuer::verify_only(pinned)),
            None => Issuer::random().ok_or_else(|| config("this host gives no random bytes")),
        };
    };
    let shown = path.display();
    let bytes = pod_core::files::read_secret(path, 4096).map_err(|why| config(format!("--cover-issuer-key {why}")))?;
    let text = String::from_utf8(bytes).map_err(|_| config(format!("--cover-issuer-key {shown}: not text")))?;
    let signing = wire::parse_issuer_seed(&text).map_err(|why| config(format!("--cover-issuer-key {shown}: {why}")))?;
    let issuer = Issuer::from_signing(signing);
    if let Some(pinned) = pinned
        && pinned != issuer.pinned()
    {
        let print: String = pinned.as_bytes()[..8].iter().map(|byte| format!("{byte:02x}")).collect();
        return Err(config(format!(
            "--cover-issuer-key {shown} is not the key of --cover-issuer-public (key {}, pinned {print})",
            issuer.fingerprint()
        )));
    }
    Ok(issuer)
}

/// The cover of the flags for the names `names`, and the owner's control
/// socket, bound now; none with no `--cover`. A tree that is missing or
/// unread, and a socket that cannot be bound, stop the start (78).
pub fn open(flags: &Flags) -> Result<Option<(Arc<Cover>, Control)>, Failure> {
    let (Some(dir), Some(socket)) = (&flags.cover, &flags.control_socket) else { return Ok(None) };
    let shown = dir.display();
    if !dir.is_dir() {
        return Err(config(format!("--cover {shown}: not a directory")));
    }
    let site = Site::load(dir).map_err(|e| config(format!("--cover {shown}: {e}")))?;
    let key = super::args::secret_path(&flags.cover_issuer_key, super::args::COVER_KEY);
    let issuer = issuer(key.as_deref(), flags.cover_issuer_public.as_deref())?;
    let (name, owned) = flags.names.split_first().ok_or_else(|| usage("--cover needs a --name"))?;
    let script = flags.cover_script.as_deref().map(script).transpose()?;
    let cover = Cover::new(site, name, owned, issuer, flags.cover_server.as_deref(), script)
        .map_err(|why| usage(format!("--cover {shown}: {why}")))?;
    let path = socket.to_str().ok_or_else(|| usage("--control-socket: the path is not UTF-8"))?;
    let control = Control::bind(path).map_err(|why| config(format!("--control-socket {why}")))?;
    Ok(Some((cover, control)))
}

/// The words of the first line of a cover.
pub fn shown(cover: &Cover, control: &Control) -> String {
    let issuer = cover.issuer();
    let key = match issuer.signs() {
        true => format!("the issuer key {} signs its credentials", issuer.fingerprint()),
        false => format!("it checks the credentials of the pinned key {}", issuer.fingerprint()),
    };
    let note = control.note().map(|note| format!(" ({note})")).unwrap_or_default();
    format!(
        "the ssh road under the cover of a site (Server: {}) for {}; {key}; the documents and the probes on {}{note}",
        cover.server,
        cover.owned_names().join(", "),
        control.path().display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_issuer_is_a_file_a_pinned_key_or_one_of_this_run() {
        let dir = std::env::temp_dir().join(format!("podrelay-cover-issuer-{}", std::process::id()));
        pod_core::files::private_dir(&dir).unwrap();
        let file = dir.join("issuer");
        std::fs::write(&file, format!("{}\n", "11".repeat(32))).unwrap();
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        let read = issuer(Some(&file), None).unwrap();
        assert!(read.signs());
        assert_eq!(read.pinned(), wire::issuer_signing_key(&[0x11; 32]).verifying_key());
        let public = "11".repeat(32);
        let pinned_hex: String = read.pinned().as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert!(issuer(Some(&file), Some(&pinned_hex)).is_ok());
        let only = issuer(None, Some(&pinned_hex)).unwrap();
        assert!(!only.signs() && only.pinned() == read.pinned());
        let other = wire::issuer_signing_key(&[0x22; 32]).verifying_key();
        let other_hex: String = other.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let refused = issuer(Some(&file), Some(&other_hex)).unwrap_err();
        assert_eq!(refused.class, Class::Config);
        assert!(refused.to_string().contains("is not the key of --cover-issuer-public"), "{refused}");
        assert!(!refused.to_string().contains(&public), "the secret is never said: {refused}");
        assert!(issuer(None, Some("zz")).unwrap_err().to_string().contains("--cover-issuer-public: "));
        assert!(issuer(None, None).unwrap().signs(), "a key of this run");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_or_undated_cover_script_is_refused_at_the_start() {
        let dir = std::env::temp_dir().join(format!("podrelay-cover-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = script(&dir.join("no-such-script.toml")).unwrap_err();
        assert_eq!(missing.class, Class::Config);
        assert!(missing.to_string().contains("is not there"), "{missing}");
        let undated = dir.join("undated.toml");
        std::fs::write(&undated, "cover_version = \"pod-cover test\"\n[split]\nmin = 16\nmax = 4096\n").unwrap();
        let refused = script(&undated).unwrap_err();
        assert_eq!(refused.class, Class::Config);
        assert!(refused.to_string().contains("has no date"), "{refused}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A wildcard leaf and a leaf with no DNS name are refused with or
    /// without a cover; under a cover, a leaf that does not hold each
    /// `--name`, and no leaf yet, are refused too. Each line names the flag
    /// that gave the leaf.
    #[test]
    fn a_wildcard_and_a_name_that_the_leaf_does_not_hold_are_refused() {
        let leaf = |names: &[&str]| pod_acme::certs::Leaf {
            names: names.iter().map(|n| n.to_string()).collect(),
            not_before: 0,
            not_after: 1,
        };
        let names = ["relay.example.org".to_string(), "b.example.org".to_string()];
        for cover in [true, false] {
            let refused = hygiene("--cert c.pem", Some(&leaf(&["*.example.org"])), &names, cover).unwrap_err();
            assert_eq!(refused.class, Class::Config);
            assert!(refused.to_string().contains("--cert c.pem: the certificate names the wildcard *.example.org"));
            let none = hygiene("--cert c.pem", Some(&leaf(&[])), &names, cover).unwrap_err();
            assert!(none.to_string().contains("--cert c.pem: the certificate names no DNS name"), "{none}");
        }
        let one = leaf(&["relay.example.org"]);
        let refused = hygiene("--cert c.pem", Some(&one), &names, true).unwrap_err();
        assert_eq!(refused.class, Class::Config);
        assert!(refused.to_string().contains("not the --name b.example.org that the cover answers"), "{refused}");
        assert!(hygiene("--cert c.pem", Some(&one), &names, false).is_ok(), "no cover, no rule of the names");
        let both = leaf(&["relay.example.org", "b.example.org"]);
        assert!(hygiene("--cert c.pem", Some(&both), &["RELAY.example.org".to_string()], true).is_ok());
        assert!(hygiene("--acme", None, &names, true).unwrap_err().to_string().contains("is not held yet"));
        assert!(hygiene("--acme", None, &names, false).is_ok());
    }

    /// The flags of a cover go with `--cover`, which goes with the ssh road
    /// and the control socket alone, each refusal in its own words (64).
    #[test]
    fn the_flags_of_a_cover_go_with_it() {
        use clap::Parser as _;
        let flags = |more: &[&str]| {
            let mut words = vec!["podrelay", "serve", "--name", "relay.test", "--cert", "c.pem"];
            words.extend(more);
            match crate::Cli::try_parse_from(words).unwrap().command {
                crate::Cmd::Serve { flags } => flags,
                _ => unreachable!("serve"),
            }
        };
        let cover = ["--cover", "site", "--control-socket", "c.sock"];
        for (more, ssh, others, says) in [
            (&["--cover-server", "nginx"][..], true, false, "--cover-server goes with --cover DIR"),
            (&["--control-socket", "c.sock"], true, false, "--control-socket goes with --cover DIR"),
            (&["--cover-script", "s.toml"], true, false, "--cover-script goes with --cover DIR"),
            (&["--cover-issuer-public", "00"], true, false, "--cover-issuer-key and --cover-issuer-public go"),
            (&["--cover", "site"], true, false, "--cover needs --control-socket PATH"),
            (&[&cover[..], &["--sshd", "127.0.0.1:22"]].concat(), true, false, "--sshd does not go with --cover"),
            (&cover, false, false, "--cover goes with --forward-secret"),
            (&cover, true, true, "a DERP or iroh client carries no credential"),
        ] {
            let refused = check(&flags(more), ssh, others).unwrap_err();
            assert_eq!(refused.class, Class::Usage, "{more:?}");
            assert!(refused.to_string().contains(says), "{more:?}: {refused}");
        }
        assert!(check(&flags(&cover), true, false).is_ok());
        assert!(check(&flags(&[]), false, true).is_ok(), "no cover, no rule");
    }
}
