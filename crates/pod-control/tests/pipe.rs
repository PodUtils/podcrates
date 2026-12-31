//! The server on a Windows named pipe, with a client: the methods, the
//! conformance check and the deadline of a line (the jobs of Windows in
//! nightly.yml run it).

#![cfg(windows)]

mod common;

use std::io::Write;
use std::time::{Duration, Instant};

use pod_control::{Client, ClientSettings, conformance, pipe};

fn name(test: &str) -> String {
    format!(r"\\.\pipe\pod-control-{test}-{}", std::process::id())
}

fn start(test: &str, settings: pod_control::Settings) -> (pipe::Server, String) {
    let name = name(test);
    let (server, incoming) = pipe::serve(&name, settings, common::catalogue()).unwrap();
    let mut host = common::Recorder { log: common::Log::default() };
    std::thread::spawn(move || incoming.serve(&mut host));
    (server, name)
}

#[test]
fn a_pipe_answers_each_method_and_conforms() {
    let (_server, name) = start("each", common::settings());
    let mut c = Client::connect_pipe(&name, ClientSettings::default()).unwrap();
    assert_eq!(c.version().unwrap().program, "pod-control-test");
    assert_eq!(c.status().unwrap()["slots"][0]["principal"], "shared");
    let mut connect = || Client::connect_pipe(&name, ClientSettings::default());
    let found = conformance::check(&mut connect, &conformance::Options::default());
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_second_server_of_one_name_is_refused() {
    let (_server, name) = start("twice", common::settings());
    let again = pipe::serve(&name, common::settings(), common::catalogue());
    assert_eq!(again.err().map(|e| e.kind()), Some(std::io::ErrorKind::AddrInUse));
}

#[test]
fn a_slow_client_of_a_pipe_is_cut_at_the_read_timeout() {
    let mut settings = common::settings();
    settings.read_timeout = Duration::from_millis(300);
    let (_server, name) = start("slow", settings);
    let mut s = std::fs::OpenOptions::new().read(true).write(true).open(&name).unwrap();
    let started = Instant::now();
    let mut closed = false;
    while started.elapsed() < Duration::from_secs(5) {
        if s.write_all(b" ").is_err() {
            closed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(closed, "the connection was not cut");
}

/// The owner of the pipe says whose it is: a pipe that the group of the
/// administrators owns is any administrator's, also when its process is of
/// this user. The server gives its pipe this user as its owner.
#[test]
fn a_pipe_that_this_user_does_not_own_is_refused() {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::CreateNamedPipeW;

    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let ours = pod_core::files::user_sid().unwrap();
    let (_server, served) = start("owned", common::settings());
    let client = std::fs::OpenOptions::new().read(true).write(true).open(&served).unwrap();
    assert_eq!(pod_core::files::owner_of_pipe(&client).unwrap(), ours);

    let mut descriptor = std::ptr::null_mut();
    let list = wide(&format!("O:BAD:P(A;;FA;;;{ours})"));
    // SAFETY: the text ends with a NUL, and the descriptor is freed below.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            list.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(made, 0);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let theirs = name("theirs");
    // SAFETY: the name ends with a NUL; the attributes and their descriptor
    // live through the call.
    let pipe =
        unsafe { CreateNamedPipeW(wide(&theirs).as_ptr(), PIPE_ACCESS_DUPLEX, 0, 1, 4096, 4096, 0, &attributes) };
    let failed = std::io::Error::last_os_error();
    // SAFETY: allocated above, and no longer used.
    unsafe { LocalFree(descriptor) };
    if pipe == INVALID_HANDLE_VALUE {
        eprintln!("skipped: only an administrator gives a pipe to their group: {failed}");
        return;
    }
    // SAFETY: a new handle that the file owns from here.
    let _pipe = unsafe { std::fs::File::from_raw_handle(pipe as _) };
    let e = pipe::connect(&theirs).err().expect("the owner is not this user");
    assert!(e.kind() == std::io::ErrorKind::PermissionDenied && e.to_string().contains("S-1-5-32-544"), "{e}");
}
