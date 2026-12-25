//! The cover of `podrelay serve` (podssh #225, T-764 to T-767, T-3693): on by
//! default with the ssh road alone, `--cover DIR` for a tree of the
//! operator's and `--no-cover` to turn it off. The static site of the
//! daemon's names, its `Server` value, the operator's issuer key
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

/// Whether the cover is on: `--cover` asks for it; with no `--cover` it is on
/// by default where it can hide the roads, that is with the ssh road alone,
/// no `--sshd` and no `--no-cover`.
pub fn applies(flags: &Flags, ssh_on: bool, other_roads: bool) -> bool {
    flags.cover.is_some() || (!flags.no_cover && ssh_on && !other_roads && flags.sshd.is_none())
}

/// What `GET /` gives where there is no cover, for the first line of the
/// daemon.
pub fn absent(flags: &Flags) -> &'static str {
    if flags.no_cover {
        "no cover (--no-cover): GET / gives the page of the roads"
    } else {
        "no cover: it needs the ssh road alone, with no --sshd and no --nets; GET / gives the page of the roads"
    }
}

/// The flags of a cover where there is none, a cover flag with `--no-cover`,
/// and the roads that a cover cannot hide, are each a usage error (64).
pub fn check(flags: &Flags, ssh_on: bool, other_roads: bool) -> Result<(), Failure> {
    let given = [
        ("--cover-server", flags.cover_server.is_some()),
        ("--control-socket", flags.control_socket.is_some()),
        ("--cover-script", flags.cover_script.is_some()),
        ("--cover-issuer-key", flags.cover_issuer_key.is_some()),
        ("--cover-issuer-public", flags.cover_issuer_public.is_some()),
    ];
    if let Some((name, _)) = given.iter().find(|(_, set)| *set)
        && !applies(flags, ssh_on, other_roads)
    {
        return Err(usage(if flags.no_cover {
            format!("{name} does not go with --no-cover")
        } else {
            format!("{name} needs the cover, which goes with the ssh road alone: no DERP, no iroh and no --sshd")
        }));
    }
    if flags.cover.is_none() {
        return Ok(());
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

/// The cover and the owner's control socket, if `--control-socket` names one.
pub type Opened = (Arc<Cover>, Option<Control>);

/// The cover of the flags where it is on: the tree of `--cover`, else the
/// built-in site. The owner's control socket is bound now when `--control-socket`
/// names one; with none, the documents and the probes stay off the public
/// listener. A tree that is missing or unread, and a socket that cannot be
/// bound, stop the start (78).
pub fn open(flags: &Flags, on: bool) -> Result<Option<Opened>, Failure> {
    if !on {
        return Ok(None);
    }
    let (site, shown) = match &flags.cover {
        Some(dir) => {
            let shown = format!("--cover {}", dir.display());
            if !dir.is_dir() {
                return Err(config(format!("{shown}: not a directory")));
            }
            (Site::load(dir).map_err(|e| config(format!("{shown}: {e}")))?, shown)
        }
        None => (Site::neutral(), "the built-in site".to_string()),
    };
    let key = super::args::secret_path(&flags.cover_issuer_key, super::args::COVER_KEY);
    let issuer = issuer(key.as_deref(), flags.cover_issuer_public.as_deref())?;
    let (name, owned) = flags.names.split_first().ok_or_else(|| usage("the cover needs a --name"))?;
    let script = flags.cover_script.as_deref().map(script).transpose()?;
    let cover = Cover::new(site, name, owned, issuer, flags.cover_server.as_deref(), script)
        .map_err(|why| usage(format!("{shown}: {why}")))?;
    let control = match &flags.control_socket {
        Some(socket) => {
            let path = socket.to_str().ok_or_else(|| usage("--control-socket: the path is not UTF-8"))?;
            Some(Control::bind(path).map_err(|why| config(format!("--control-socket {why}")))?)
        }
        None => None,
    };
    Ok(Some((cover, control)))
}

/// The words of the first line of a cover.
pub fn shown(cover: &Cover, control: Option<&Control>) -> String {
    let issuer = cover.issuer();
    let key = match issuer.signs() {
        true => format!("the issuer key {} signs its credentials", issuer.fingerprint()),
        false => format!("it checks the credentials of the pinned key {}", issuer.fingerprint()),
    };
    let documents = match control {
        Some(control) => {
            let note = control.note().map(|note| format!(" ({note})")).unwrap_or_default();
            format!("the documents and the probes on {}{note}", control.path().display())
        }
        None => "the documents and the probes are off the public listener".to_string(),
    };
    format!(
        "the ssh road under the cover of a site (Server: {}) for {}; {key}; {documents}",
        cover.server,
        cover.owned_names().join(", "),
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
        #[cfg(unix)]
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

    fn flags(more: &[&str]) -> Flags {
        use clap::Parser as _;
        let mut words = vec!["podrelay", "serve", "--name", "relay.test", "--cert", "c.pem"];
        words.extend(more);
        match crate::Cli::try_parse_from(words).unwrap().command {
            crate::Cmd::Serve { flags } => flags,
            _ => unreachable!("serve"),
        }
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

    /// The flags of a cover go with a cover, which goes with the ssh road
    /// and no `--sshd`, each refusal in its own words (64).
    #[test]
    fn the_flags_of_a_cover_go_with_it() {
        let cover = ["--cover", "site", "--control-socket", "c.sock"];
        for (more, ssh, others, says) in [
            (&["--cover-server", "nginx", "--no-cover"][..], true, false, "--cover-server does not go with --no-cover"),
            (&["--control-socket", "c.sock", "--no-cover"], true, false, "--control-socket does not go with"),
            (&["--cover-server", "x"], false, false, "--cover-server needs the cover"),
            (&["--control-socket", "c.sock"], true, true, "--control-socket needs the cover"),
            (&["--cover-script", "s.toml", "--sshd", "127.0.0.1:22"], true, false, "--cover-script needs the cover"),
            (&["--cover-issuer-public", "00"], false, false, "--cover-issuer-public needs the cover"),
            (&[&cover[..], &["--sshd", "127.0.0.1:22"]].concat(), true, false, "--sshd does not go with --cover"),
            (&cover, false, false, "--cover goes with --forward-secret"),
            (&cover, true, true, "a DERP or iroh client carries no credential"),
        ] {
            let refused = check(&flags(more), ssh, others).unwrap_err();
            assert_eq!(refused.class, Class::Usage, "{more:?}");
            assert!(refused.to_string().contains(says), "{more:?}: {refused}");
        }
        assert!(check(&flags(&cover), true, false).is_ok());
        assert!(check(&flags(&["--cover", "site"]), true, false).is_ok(), "no socket: the documents stay off");
        assert!(check(&flags(&["--cover-server", "x"]), true, false).is_ok(), "the default cover takes its flags");
        assert!(check(&flags(&[]), false, true).is_ok(), "no cover, no rule");
    }

    /// With no flag the cover is on for the ssh road alone; `--no-cover`, a
    /// DERP or iroh road, an sshd and a daemon with no ssh road turn it off.
    #[test]
    fn the_cover_is_on_by_default_where_it_can_hide_the_roads() {
        assert!(applies(&flags(&[]), true, false));
        assert!(applies(&flags(&["--cover", "site"]), true, false));
        assert!(!applies(&flags(&["--no-cover"]), true, false));
        assert!(!applies(&flags(&[]), false, false), "no ssh road");
        assert!(!applies(&flags(&[]), true, true), "a DERP or iroh road");
        assert!(!applies(&flags(&["--sshd", "127.0.0.1:22"]), true, false));
        assert!(absent(&flags(&["--no-cover"])).contains("--no-cover"));
        assert!(absent(&flags(&[])).contains("GET / gives the page of the roads"));
    }

    /// With no flag the cover is the built-in site, with its plain `Server`,
    /// and no control socket binds.
    #[test]
    fn the_default_cover_is_the_built_in_site() {
        let (cover, control) = open(&flags(&[]), true).unwrap().expect("a cover");
        assert!(control.is_none());
        assert_eq!(cover.server, pod_cover::NEUTRAL_SERVER);
        assert_eq!(cover.owned_names(), ["relay.test"]);
        assert!(shown(&cover, None).contains("off the public listener"));
        let (named, _) = open(&flags(&["--cover-server", "plain"]), true).unwrap().unwrap();
        assert_eq!(named.server, "plain");
        assert!(open(&flags(&[]), false).unwrap().is_none());
    }
}
