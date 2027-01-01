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

/// The server of a pipe reads who its client is, and cannot act as it: the
/// client learns whose the server is only after the open.
#[test]
fn a_server_cannot_act_as_its_client() {
    use std::io::Read;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Security::{
        GetTokenInformation, RevertToSelf, SecurityIdentification, TOKEN_QUERY, TokenImpersonationLevel,
    };
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, ImpersonateNamedPipeClient};
    use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

    let name = name("acts");
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let attributes = pod_core::files::PrivateAttributes::new().unwrap();
    // SAFETY: the name ends with a NUL; the attributes live through the call.
    let pipe = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX, 0, 1, 4096, 4096, 0, attributes.as_ptr()) };
    // SAFETY: a new handle that the file owns from here.
    let mut server = unsafe { std::fs::File::from_raw_handle(pipe as _) };
    let level = std::thread::spawn(move || {
        // SAFETY: a pipe handle; no overlapped I/O.
        unsafe { ConnectNamedPipe(server.as_raw_handle(), std::ptr::null_mut()) };
        server.read_exact(&mut [0]).unwrap();
        let (mut token, mut level, mut len) = (std::ptr::null_mut(), -1i32, 0);
        // SAFETY: a pipe handle; `token` receives a handle that the file
        // closes; `level` holds the four bytes of an impersonation level.
        unsafe {
            assert_ne!(ImpersonateNamedPipeClient(server.as_raw_handle()), 0);
            let opened = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token);
            let failed = std::io::Error::last_os_error();
            RevertToSelf();
            assert_ne!(opened, 0, "{failed}");
            GetTokenInformation(token, TokenImpersonationLevel, (&raw mut level).cast(), 4, &mut len);
            drop(std::fs::File::from_raw_handle(token as _));
        }
        level
    });
    pipe::connect(&name).unwrap().write_all(b"x").unwrap();
    assert_eq!(level.join().unwrap(), SecurityIdentification, "the level of the client");
}

/// The name is the server's as long as it runs, also while each client leaves
/// at once: no other process can make the first instance of it.
#[test]
fn the_name_stays_the_servers_while_clients_come_and_go() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::CreateNamedPipeW;

    let (_server, name) = start("stays", common::settings());
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let (clients, ended) = (name.clone(), done.clone());
    let client = std::thread::spawn(move || {
        for _ in 0..5000 {
            drop(std::fs::OpenOptions::new().read(true).write(true).open(&clients));
        }
        ended.store(true, Ordering::SeqCst);
    });
    let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE;
    let mut taken = false;
    while !done.load(Ordering::SeqCst) && !taken {
        // SAFETY: the name ends with a NUL. A handle lives to the end of the
        // test, which fails then.
        taken = unsafe { CreateNamedPipeW(wide.as_ptr(), open, 0, 255, 64, 64, 0, std::ptr::null()) }
            != INVALID_HANDLE_VALUE;
    }
    client.join().unwrap();
    assert!(!taken, "another maker took the name");
}
