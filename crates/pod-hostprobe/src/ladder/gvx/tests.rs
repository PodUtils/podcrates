//! The outputs are the text of `rungvx` v0.37.10002026120700 of the pin.

use super::*;

const VERSION: &str = "rungvx v0.37.10002026120700+dirty\ncommit 199c1285c813679e518b63d1d04bc34005f02e89 (2026-12-09T03:30:17Z) modified\ngo go1.27.4 linux/amd64 GOAMD64=v1\nbuild options: cgo=0 tags=none extensions=none\n";
const INFO: &str = "OS/Arch:             linux/amd64\nGo Version:          go1.27.4\nCPUs:                4\nPage Size:           4096 B\nDefault Backend:     systrap\nAvailable Backends:  systrap\nHost Lockdown:       landlock+seccomp\nLayer Cache Dir:     /root/.cache/gvx/layers\n";
const HELP: &str = "Usage of rungvx run:\n  -P\tPublish every port\n  -allow-bind-attach rungvx mount add --type bind\n    \tAllow POSIX SCM_RIGHTS hostfs bind attachment\n  -link-socket string\n    \tAttach guest eth0 to a Unix stream socket\n  -net string\n    \tNetwork backend: nat (or bridge), wg, or none (default \"nat\")\n";

fn outputs<'a>(version: &'a str, info: &'a str, run_help: &'a str) -> Outputs<'a> {
    Outputs { version, info, run_help }
}

#[test]
fn the_build_of_the_pin_is_found_with_its_version_backend_and_lockdown() {
    let found = found("/store/rungvx", &outputs(VERSION, INFO, HELP));
    assert_eq!(
        found,
        Found::Yes(
            "rungvx v0.37.10002026120700+dirty at /store/rungvx, backend systrap, host lockdown landlock+seccomp"
                .to_string()
        )
    );
}

#[test]
fn a_binary_that_prints_no_version_is_refused() {
    for text in ["", "go version go1.27\n", "rungvx\n", "rungvx 0.37\n"] {
        let Found::No(why) = found("/bin/rungvx", &outputs(text, INFO, HELP)) else { panic!("{text:?}") };
        assert!(why.starts_with("rungvx at /bin/rungvx prints no version"), "{why}");
    }
}

#[test]
fn a_host_where_systrap_does_not_start_names_the_backend_list() {
    let none = INFO.replace("Available Backends:  systrap", "Available Backends:  kvm");
    let Found::No(why) = found("/bin/rungvx", &outputs(VERSION, &none, HELP)) else { panic!() };
    assert!(why.contains("no systrap backend (Available Backends: kvm)"), "{why}");
    let Found::No(why) = found("/bin/rungvx", &outputs(VERSION, "", HELP)) else { panic!() };
    assert!(why.contains("(Available Backends: no line)"), "{why}");
}

#[test]
fn a_list_of_backends_with_systrap_in_it_holds() {
    let two = INFO.replace("Available Backends:  systrap", "Available Backends:  kvm, systrap");
    assert!(matches!(found("/bin/rungvx", &outputs(VERSION, &two, HELP)), Found::Yes(_)));
    // A word that only contains the name is not the backend.
    let other = INFO.replace("Available Backends:  systrap", "Available Backends:  nosystrap");
    assert!(matches!(found("/bin/rungvx", &outputs(VERSION, &other, HELP)), Found::No(_)));
}

#[test]
fn a_build_without_the_patches_names_each_missing_flag() {
    let old = HELP.replace("-link-socket", "-link-sock").replace("-allow-bind-attach", "x");
    let Found::No(why) = found("/bin/rungvx", &outputs(VERSION, INFO, &old)) else { panic!() };
    assert!(why.contains("lacks -link-socket and -allow-bind-attach in `run`"), "{why}");
    let one = HELP.replace("-link-socket", "-net-link");
    let Found::No(why) = found("/bin/rungvx", &outputs(VERSION, INFO, &one)) else { panic!() };
    assert!(why.contains("lacks -link-socket in `run`") && !why.contains("-allow-bind-attach"), "{why}");
}

#[test]
fn a_lockdown_line_that_is_absent_is_said() {
    let bare: String = INFO.lines().filter(|l| !l.starts_with("Host Lockdown")).collect::<Vec<_>>().join("\n");
    let Found::Yes(text) = found("/bin/rungvx", &outputs(VERSION, &bare, HELP)) else { panic!() };
    assert!(text.ends_with("host lockdown not named"), "{text}");
}

#[test]
fn each_line_is_plain_text() {
    for out in [outputs("", INFO, HELP), outputs(VERSION, "", HELP), outputs(VERSION, INFO, "")] {
        let (Found::No(t) | Found::Yes(t)) = found("/bin/rungvx", &out) else { panic!() };
        assert!(t.chars().all(|c| c.is_ascii() && !c.is_ascii_control()), "{t}");
    }
}
