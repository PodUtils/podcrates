//! The file of a secret of a Windows service: its access list lets in the
//! administrators, SYSTEM and the account of the service, and nobody else.

#![cfg(windows)]

use std::path::Path;
use std::process::Command;

use pod_unit::install::{Host, System};

fn icacls(path: &Path, args: &[&str]) -> bool {
    Command::new("icacls").arg(path).args(args).output().expect("icacls runs").status.success()
}

/// A secret that the group Users can read is refused, and the commands of the
/// refusal leave a file that is taken. Another account that is named is one of
/// the others, but for the service that runs as it.
#[test]
fn a_secret_that_others_can_read_is_refused_and_the_remedy_works() {
    let dir = tempfile::tempdir().expect("a directory");
    let secret = dir.path().join("tunnel.token");
    std::fs::write(&secret, "made up").unwrap();
    assert!(icacls(&secret, &["/grant", "*S-1-5-32-545:(R)"]));
    let host = System::default();
    let account = "NT SERVICE\\pod-unit-no-such-service";
    let why = host.secret_closed(&secret, account).unwrap_err();
    assert!(why.contains("others can read it: the group Users"), "{why}");
    if !host.admin() {
        pod_testkit::host::skip_line("the remedy needs an administrator: this token is not one");
        return;
    }
    let (_, remedy) = why.split_once("no other may read: ").expect("a remedy");
    for command in remedy.split(", then ") {
        // PowerShell of Windows: it runs each command, as cmd.exe does.
        let command = format!("{command}; exit $LASTEXITCODE");
        let ran = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &command]).output();
        let ran = ran.unwrap();
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
    }
    assert_eq!(host.secret_closed(&secret, account), Ok(()));
    assert!(icacls(&secret, &["/grant", "*S-1-5-19:(R)"]));
    let why = host.secret_closed(&secret, account).unwrap_err();
    assert!(why.contains("others can read it: S-1-5-19"), "{why}");
    assert_eq!(host.secret_closed(&secret, "NT AUTHORITY\\LocalService"), Ok(()));
}
