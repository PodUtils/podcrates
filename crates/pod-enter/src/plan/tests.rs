use super::*;

const N: Names = Names::DEFAULT;

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| (*s).to_string()).collect()
}

fn o(xs: &[&str]) -> Vec<OsString> {
    xs.iter().map(OsString::from).collect()
}

/// True where the entry `e` starts with the bytes of `prefix`.
fn starts(e: &OsString, prefix: &str) -> bool {
    e.as_bytes().starts_with(prefix.as_bytes())
}

const NONE: &[&str] = &[];

/// An image whose config declares no `PATH` still gives its payload
/// docker's default. With none, the shell of the payload sets a `PATH`
/// that it does not export, and each child process runs with no `PATH`.
#[test]
fn an_image_with_no_path_still_gets_dockers_default() {
    let env = Plan::env_for(&N, &["container=oci"], NONE);
    assert!(env.iter().any(|e| *e == *format!("PATH={}", Plan::DEFAULT_PATH)), "{env:?}");
    assert!(env.iter().any(|e| e == "HOME=/root"), "{env:?}");
    assert!(env.iter().any(|e| e == "container=oci"), "{env:?}");
    // No HOSTNAME: there is no UTS namespace, so the variable would
    // disagree with gethostname(2).
    assert!(!env.iter().any(|e| starts(e, "HOSTNAME=")), "{env:?}");
}

/// The value of the image wins, and the value of the caller wins over it.
#[test]
fn a_declared_path_and_home_are_never_replaced_by_the_default() {
    let env = Plan::env_for(&N, &["PATH=/mine", "HOME=/somewhere"], NONE);
    assert!(env.contains(&"PATH=/mine".into()), "{env:?}");
    assert!(env.contains(&"HOME=/somewhere".into()), "{env:?}");
    assert_eq!(env.iter().filter(|e| starts(e, "PATH=")).count(), 1);

    let env = Plan::env_for(&N, &["PATH=/mine"], &["PATH=/theirs"]);
    assert_eq!(env.iter().filter(|e| starts(e, "PATH=")).count(), 1);
    assert!(env.contains(&"PATH=/theirs".into()), "{env:?}");
}

#[test]
fn dockers_entrypoint_and_cmd_rules_are_the_ones_implemented() {
    let ep = v(&["/ep"]);
    let cmd = v(&["a", "b"]);

    // Entrypoint + nothing -> Entrypoint + Cmd
    assert_eq!(Plan::argv_for(Some(&ep), Some(&cmd), NONE, None), o(&["/ep", "a", "b"]));
    // Entrypoint + args -> Entrypoint + args, and Cmd is dropped: the Cmd
    // of an image is the default arguments of its entrypoint.
    assert_eq!(Plan::argv_for(Some(&ep), Some(&cmd), &v(&["z"]), None), o(&["/ep", "z"]));
    // no Entrypoint + nothing -> Cmd
    assert_eq!(Plan::argv_for(None, Some(&cmd), NONE, None), o(&["a", "b"]));
    // no Entrypoint + args -> args
    assert_eq!(Plan::argv_for(None, Some(&cmd), &v(&["z"]), None), o(&["z"]));
    // --entrypoint replaces, and drops Cmd with it
    let other = Some(OsStr::new("/other"));
    assert_eq!(Plan::argv_for(Some(&ep), Some(&cmd), NONE, other), o(&["/other"]));
    assert_eq!(Plan::argv_for(Some(&ep), Some(&cmd), &v(&["z"]), other), o(&["/other", "z"]));
}

#[test]
fn an_empty_entrypoint_array_is_not_the_same_as_an_absent_one() {
    // An image that sets `"Entrypoint": []` cleared the entrypoint of its
    // parent; an unset one would run the parent's.
    let empty: Vec<String> = Vec::new();
    let cmd = v(&["c"]);
    assert_eq!(Plan::argv_for(Some(&empty), Some(&cmd), NONE, None), o(&["c"]));
}

#[test]
fn the_caller_wins_an_environment_name_and_the_image_copy_is_removed() {
    let out = Plan::env_for(&N, &v(&["A=1", "B=2"]), &v(&["A=9"]));
    // The docker defaults come after the declared names, so the check is
    // on the declared names in order.
    let declared: Vec<OsString> = out.iter().filter(|e| starts(e, "A=") || starts(e, "B=")).cloned().collect();
    assert_eq!(declared, o(&["B=2", "A=9"]));
    assert_eq!(out.iter().filter(|e| starts(e, "A=")).count(), 1);
}

#[test]
fn path_comes_from_the_environment_and_falls_back_to_a_stated_default() {
    assert_eq!(Plan::path_from(&o(&["PATH=/x:/y"])), o(&["/x", "/y"]));
    // The last value wins, as in env_for.
    assert_eq!(Plan::path_from(&o(&["PATH=/a", "PATH=/b"])), o(&["/b"]));
    // A name that only starts with `PATH` is another variable.
    assert_eq!(Plan::path_from(&o(&["PATH=/a", "PATHX=/b"])), o(&["/a"]));
    assert!(Plan::path_from(&[]).contains(&"/bin".into()));
}

/// The request variable never reaches the payload from the image or from
/// the caller, and an old active claim does not either.
#[test]
fn the_mode_request_and_any_stale_result_are_scrubbed() {
    let request = format!("{}=", N.mode_request);
    let active = format!("{}=", N.mode_active);
    let env = Plan::env_for(&N, &[format!("{request}memfd")], &["A=1"]);
    assert!(!env.iter().any(|e| starts(e, &request)), "{env:?}");
    assert!(env.iter().any(|e| e == "A=1"), "{env:?}");

    let env = Plan::env_for(&N, NONE, &[format!("{request}cache")]);
    assert!(!env.iter().any(|e| starts(e, &request)), "{env:?}");

    let env = Plan::env_for(&N, &[format!("{active}memfd")], NONE);
    assert!(!env.iter().any(|e| starts(e, &active)), "{env:?}");
}

/// The request goes out and the entered rung comes in under the other
/// name; an old claim is replaced, not doubled.
#[test]
fn the_entered_rung_is_reported_under_a_different_name() {
    let mut env = o(&[&format!("{}=memfd", N.mode_request), "A=1"]);
    Plan::set_active_mode(&N, &mut env, "chroot");
    assert!(env.contains(&format!("{}=chroot", N.mode_active).into()), "{env:?}");
    assert!(!env.iter().any(|e| starts(e, &format!("{}=", N.mode_request))), "{env:?}");
    assert!(env.contains(&"A=1".into()), "{env:?}");

    Plan::set_active_mode(&N, &mut env, "memfd");
    let active = format!("{}=", N.mode_active);
    assert_eq!(env.iter().filter(|e| starts(e, &active)).count(), 1, "{env:?}");
    assert!(env.contains(&format!("{active}memfd").into()), "{env:?}");
}

#[test]
fn a_name_with_a_slash_is_a_path_and_never_searched_on_path() {
    let mut p = Plan {
        argv: o(&["/bin/echo", "hi"]),
        env: Vec::new(),
        working_dir: String::new(),
        fds: Fds::default(),
        banner: String::new(),
        path_dirs: o(&["/usr/bin", "/bin"]),
        names: N,
        limits: Vec::new(),
        no_new_privs: false,
        die_with_parent: false,
        confine: None,
        hostname: None,
        volumes: Vec::new(),
        userns_ids: None,
        userns_range: None,
        pid_namespace: false,
        proc: Default::default(),
        proc_required: false,
        tmpfs: Vec::new(),
        relay_title: None,
        read_only_root: false,
        qemu: None,
        pts: crate::PtsSource::New,
        umask: None,
        caps: None,
        net: crate::Net::Host,
        ipc: false,
        seccomp: None,
    };
    assert_eq!(p.program_candidates(), o(&["/bin/echo"]));

    p.argv = o(&["echo"]);
    assert_eq!(p.program_candidates(), o(&["/usr/bin/echo", "/bin/echo"]));

    // A relative path with a slash is a path, not a lookup in PATH: `./x`
    // is the `x` of the working directory.
    p.argv = o(&["./x"]);
    assert_eq!(p.program_candidates(), o(&["./x"]));

    // A name that is not UTF-8 gives each candidate with its bytes.
    p.argv = vec![OsString::from_vec(b"t\xff".to_vec())];
    let want: Vec<OsString> =
        [&b"/usr/bin/t\xff"[..], b"/bin/t\xff"].iter().map(|b| OsString::from_vec(b.to_vec())).collect();
    assert_eq!(p.program_candidates(), want);
    assert_eq!(p.shown_program(), "\"t\\xFF\"");
}

/// A word and a value that are not UTF-8 keep each byte through
/// [`Plan::argv_for`] and [`Plan::env_for`]: `execve` takes bytes.
#[test]
fn a_word_that_is_not_utf8_keeps_its_bytes() {
    let word = OsString::from_vec(b"caf\xe9".to_vec());
    let var = OsString::from_vec(b"X=\xff\xfe".to_vec());
    let argv = Plan::argv_for(Some(&v(&["/ep"])), None, std::slice::from_ref(&word), None);
    assert_eq!(argv, vec![OsString::from("/ep"), word.clone()]);
    let argv = Plan::argv_for(None::<&[String]>, None, std::slice::from_ref(&word), Some(&word));
    assert_eq!(argv, vec![word.clone(), word.clone()]);
    let env = Plan::env_for(&N, &["X=1"], std::slice::from_ref(&var));
    assert!(env.contains(&var), "{env:?}");
    assert!(!env.contains(&"X=1".into()), "{env:?}");
    // A `PATH` directory that is not UTF-8 stays, as bytes, and the child
    // tries it in its place.
    let path = OsString::from_vec(b"PATH=/a:/\xff:/b".to_vec());
    let dirs = Plan::path_from(&[path]);
    assert_eq!(dirs, vec![OsString::from("/a"), OsString::from_vec(b"/\xff".to_vec()), OsString::from("/b")]);
}
