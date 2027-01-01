#![cfg(all(feature = "async", any(unix, windows)))]

use crate::Class;
use crate::held_stdin::{Capability, HeldStdin, Movement, Settings};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
#[cfg(any(target_os = "linux", windows))]
use std::time::Duration;
use tokio::io::AsyncReadExt;

fn pipe(settings: Settings) -> (HeldStdin, io::PipeReader, io::PipeWriter) {
    let (reader, writer) = io::pipe().unwrap();
    #[cfg(unix)]
    let owned = std::os::fd::OwnedFd::from(reader.try_clone().unwrap());
    #[cfg(windows)]
    let owned = std::os::windows::io::OwnedHandle::from(reader.try_clone().unwrap());
    (HeldStdin::from_file(File::from(owned), settings).unwrap(), reader, writer)
}

#[test]
fn movement_preserves_each_cause_until_a_read_or_write() {
    for cause in [Class::Usage, Class::NotFound, Class::Unavailable, Class::TempFail, Class::Refused, Class::Config] {
        for seen in [false, true] {
            for taken in [false, true] {
                for written in [false, true] {
                    let movement = Movement { seen, taken, written };
                    assert_eq!(movement.exit_class(cause), if taken || written { Class::IoErr } else { cause });
                }
            }
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
#[tokio::test(start_paused = true)]
async fn growth_while_held_then_deadline_and_yes() {
    let settings = Settings { limit: 10, time: Duration::from_secs(2) };
    let (mut held, _, mut writer) = pipe(settings);
    writer.write_all(b"a").unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'a');
    let mut one = [0; 1];
    tokio::select! {
        biased;
        _ = held.read(&mut one) => panic!("no new input"),
        _ = std::future::ready(()) => {}
    }
    writer.write_all(b"bc").unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'b');
    assert!(held.preview_wakeups() > 0);
    tokio::time::advance(settings.time).await;
    tokio::select! {
        biased;
        _ = held.read(&mut one) => panic!("deadline must park the preview"),
        _ = std::future::ready(()) => {}
    }
    let wakes = held.preview_wakeups();
    held.said_yes().unwrap();
    drop(writer);
    assert_eq!(held.read_u8().await.unwrap(), b'c');
    assert_eq!(held.read(&mut one).await.unwrap(), 0);
    assert_eq!(held.preview_wakeups(), wakes);
}

#[cfg(any(target_os = "linux", windows))]
#[tokio::test]
async fn commit_consumes_only_the_prefix_returned_to_the_program() {
    for (total, one_byte, count) in [(64 * 1024, false, 1), (1024 * 1024, false, 173), (64 * 1024, true, 137)] {
        let data: Vec<_> = (0u8..=250).cycle().take(total).collect();
        let (mut held, _, mut writer) = pipe(Settings { limit: count, ..Settings::default() });
        let sent = data.clone();
        let thread = std::thread::spawn(move || {
            for chunk in sent.chunks(if one_byte { 1 } else { sent.len() }) {
                writer.write_all(chunk).unwrap();
            }
        });
        let mut bytes = vec![0; count];
        held.read_exact(&mut bytes).await.unwrap();
        let mut next = [0];
        tokio::select! {
            biased;
            _ = held.read(&mut next) => panic!("limit must park the preview"),
            _ = std::future::ready(()) => {}
        }
        held.said_yes().unwrap();
        held.read_to_end(&mut bytes).await.unwrap();
        thread.join().unwrap();
        assert_eq!(bytes.len(), total);
        assert_eq!(bytes, data);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn full_pipe_keeps_all_bytes_until_yes() {
    use std::os::fd::AsRawFd;
    let (mut held, reader, mut writer) = pipe(Settings::default());
    let size = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_GETPIPE_SZ) };
    assert!(size > 0);
    let bytes: Vec<_> = (0u8..=250).cycle().take(size as usize).collect();
    writer.write_all(&bytes).unwrap();
    let mut first = [0; 17];
    held.read_exact(&mut first).await.unwrap();
    let queued = || {
        let mut n = 0;
        assert_eq!(unsafe { libc::ioctl(reader.as_raw_fd(), libc::FIONREAD, &raw mut n) }, 0);
        n
    };
    assert_eq!(queued(), size);
    held.said_yes().unwrap();
    assert_eq!(queued(), size - 17);
    drop(writer);
    let mut rest = Vec::new();
    held.read_to_end(&mut rest).await.unwrap();
    assert_eq!([first.as_slice(), &rest].concat(), bytes);
}

#[cfg(any(target_os = "linux", windows))]
#[tokio::test]
async fn another_reader_can_take_the_head() {
    let (mut held, mut other, mut writer) = pipe(Settings::default());
    writer.write_all(b"abc").unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'a');
    other.read_exact(&mut [0]).unwrap();
    assert!(held.said_yes().is_err());
    assert!(!held.movement().taken);
    drop(writer);
    let mut rest = Vec::new();
    other.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"bc");
}

#[tokio::test]
async fn writer_closes_without_sending_anything() {
    let (mut held, _, writer) = pipe(Settings::default());
    drop(writer);
    if held.capability() == Capability::WaitForYes {
        held.said_yes().unwrap();
    }
    let mut buf = [0];
    assert_eq!(held.read(&mut buf).await.unwrap(), 0);
    assert_eq!(held.movement(), Movement::default());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn eof_with_a_prefix_still_allows_either_verdict() {
    for yes in [true, false] {
        let (mut held, mut other, mut writer) = pipe(Settings::default());
        writer.write_all(b"bye").unwrap();
        drop(writer);
        let mut early = Vec::new();
        held.read_to_end(&mut early).await.unwrap();
        assert_eq!(early, b"bye");
        if yes {
            held.said_yes().unwrap();
        } else {
            held.said_no().unwrap();
        }
        let mut left = Vec::new();
        other.read_to_end(&mut left).unwrap();
        assert_eq!(left, if yes { &b""[..] } else { b"bye" });
    }
}

#[tokio::test]
async fn no_restores_only_an_exclusive_file_cursor() {
    let mut original = File::open("Cargo.toml").unwrap();
    for interfere in [false, true] {
        original.seek(io::SeekFrom::Start(7)).unwrap();
        let mut held = HeldStdin::from_file(original.try_clone().unwrap(), Settings::default()).unwrap();
        assert_eq!(held.capability(), Capability::SeekBack);
        held.read_exact(&mut [0; 3]).await.unwrap();
        assert_eq!(original.stream_position().unwrap(), 10);
        if interfere {
            original.read_exact(&mut [0]).unwrap();
        }
        assert_eq!(held.said_no().is_err(), interfere);
        assert_eq!(original.stream_position().unwrap(), if interfere { 11 } else { 7 });
        assert_eq!(held.movement().taken, interfere);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn socket_preview_survives_a_refusal() {
    use std::os::fd::OwnedFd;
    let (socket, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut reader = socket.try_clone().unwrap();
    let mut held = HeldStdin::from_file(File::from(OwnedFd::from(socket)), Settings::default()).unwrap();
    assert_eq!(held.capability(), Capability::Socket);
    writer.write_all(b"hi").unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'h');
    held.said_no().unwrap();
    let mut bytes = [0; 2];
    reader.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"hi");
}

#[cfg(unix)]
#[tokio::test]
async fn null_is_immediate_eof() {
    let mut input = HeldStdin::from_file(File::open("/dev/null").unwrap(), Settings::default()).unwrap();
    assert_eq!(input.capability(), Capability::Empty);
    assert_eq!(input.read(&mut [0]).await.unwrap(), 0);
}

/// The two ends of a named pipe with `flags` and `mode`.
#[cfg(windows)]
fn named_pipe(name: &str, flags: u32, mode: u32) -> (File, File) {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::PIPE_ACCESS_INBOUND, System::Pipes::CreateNamedPipeW,
    };
    let path = format!(r"\\.\pipe\pod-core-held-{name}-{}", std::process::id());
    let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
    let access = PIPE_ACCESS_INBOUND | flags;
    let raw = unsafe { CreateNamedPipeW(wide.as_ptr(), access, mode, 1, 4096, 4096, 0, std::ptr::null()) };
    assert_ne!(raw, INVALID_HANDLE_VALUE);
    let server = unsafe { File::from_raw_handle(raw) };
    (server, std::fs::OpenOptions::new().write(true).open(path).unwrap())
}

/// A message that is longer than each read comes whole.
#[cfg(windows)]
#[tokio::test]
async fn a_long_message_of_a_message_pipe_comes_whole() {
    use windows_sys::Win32::{
        Storage::FileSystem::FILE_FLAG_OVERLAPPED,
        System::Pipes::{PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE},
    };
    for (name, flags) in [("whole", 0), ("whole-overlapped", FILE_FLAG_OVERLAPPED)] {
        let (server, mut writer) = named_pipe(name, flags, PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE);
        let mut held = HeldStdin::from_file(server, Settings::default()).unwrap();
        assert_eq!(held.capability(), Capability::WaitForYes);
        let message = [b'm'; 70_000];
        let writes = std::thread::spawn(move || writer.write_all(&message).unwrap());
        held.said_yes().unwrap();
        let mut got = Vec::new();
        held.read_to_end(&mut got).await.unwrap();
        writes.join().unwrap();
        assert_eq!((got.len(), got.iter().all(|b| *b == b'm')), (message.len(), true), "{name}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn named_byte_pipe_previews_then_commits() {
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
    let (server, mut writer) = named_pipe("bytes", FILE_FLAG_OVERLAPPED, 0);
    let mut refused = HeldStdin::from_file(server.try_clone().unwrap(), Settings::default()).unwrap();
    let mut held = HeldStdin::from_file(server, Settings::default()).unwrap();
    assert_eq!(held.capability(), Capability::Pipe);
    writer.write_all(b"ok").unwrap();
    assert_eq!(refused.read_u8().await.unwrap(), b'o');
    refused.said_no().unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'o');
    held.said_yes().unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'k');
    // Queue an idle read before the writer closes.
    let mut byte = [0];
    tokio::select! {
        biased;
        _ = held.read(&mut byte) => panic!("pipe is empty"),
        _ = std::future::ready(()) => {}
    }
    drop(writer);
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), held.read(&mut byte)).await.unwrap().unwrap(), 0);
}

#[cfg(any(target_os = "linux", windows))]
mod speed;

#[cfg(target_os = "linux")]
#[tokio::test]
async fn commit_a_whole_large_pipe_including_its_last_byte() {
    use std::os::fd::{AsRawFd, OwnedFd};
    for size in [64 * 1024, 1024 * 1024] {
        let (reader, mut writer) = io::pipe().unwrap();
        let capacity = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_SETPIPE_SZ, size as i32) };
        if capacity < 0 {
            let e = io::Error::last_os_error();
            assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
            eprintln!("cannot grow pipe to {size} bytes: {e}");
            continue;
        }
        assert!(capacity as usize >= size);
        let mut held =
            HeldStdin::from_file(File::from(OwnedFd::from(reader)), Settings { limit: size, ..Settings::default() })
                .unwrap();
        let first: Vec<_> = (0u8..=250).cycle().take(size).collect();
        writer.write_all(&first).unwrap();
        let mut got = vec![0; size];
        tokio::time::timeout(Duration::from_secs(3), held.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(got, first);
        held.said_yes().unwrap();
        writer.write_all(b"tail").unwrap();
        drop(writer);
        let mut tail = Vec::new();
        held.read_to_end(&mut tail).await.unwrap();
        assert_eq!(tail, b"tail");
    }
}

#[tokio::test]
async fn strict_hold_waits_for_yes_and_tracks_successful_stdout_counts() {
    let (mut input, _, mut writer) = pipe(Settings { limit: 0, ..Settings::default() });
    writer.write_all(b"x").unwrap();
    drop(writer);
    assert_eq!(input.capability(), Capability::WaitForYes);
    tokio::select! {
        biased;
        _ = input.read_u8() => panic!("read before yes"),
        _ = std::future::ready(()) => {}
    }
    input.wrote(0);
    assert_eq!(input.exit_class(Class::Config).await, Class::Config);
    input.wrote(1);
    assert_eq!(input.exit_class(Class::Config).await, Class::IoErr);
    input.said_yes().unwrap();
    assert_eq!(input.read_u8().await.unwrap(), b'x');
    assert!(input.movement().taken);
}

#[cfg(windows)]
#[tokio::test]
async fn failure_while_an_accepted_pipe_waits_for_its_first_byte() {
    let (mut input, _, _writer) = pipe(Settings::default());
    input.said_yes().unwrap();
    tokio::select! {
        biased;
        _ = input.read_u8() => panic!("pipe is empty"),
        _ = std::future::ready(()) => {}
    }
    let class = tokio::time::timeout(Duration::from_secs(5), input.exit_class(Class::Unavailable)).await.unwrap();
    assert_eq!(class, Class::Unavailable);
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn mac_pipe_waits_for_yes() {
    let (mut held, _, mut writer) = pipe(Settings::default());
    assert_eq!(held.capability(), Capability::WaitForYes);
    writer.write_all(b"a").unwrap();
    tokio::select! {
        biased;
        _ = held.read_u8() => panic!("pipe was read"),
        _ = std::future::ready(()) => {}
    }
    held.said_yes().unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'a');
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test]
async fn terminal_waits_for_yes() {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (-1, -1);
    assert_eq!(
        unsafe {
            libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        },
        0
    );
    let mut master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };
    let mut held = HeldStdin::from_file(slave, Settings::default()).unwrap();
    assert_eq!(held.capability(), Capability::WaitForYes);
    master.write_all(b"ok\n").unwrap();
    held.said_yes().unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'o');
}

#[cfg(any(target_os = "linux", windows))]
#[tokio::test(start_paused = true)]
async fn a_verdict_cancels_the_registered_timer() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Wake, Waker};
    struct Count(AtomicUsize);
    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    for accept in [false, true] {
        let (mut held, _, _writer) = pipe(Settings::default());
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(count.clone());
        let mut cx = Context::from_waker(&waker);
        let mut read = std::pin::pin!(held.read_u8());
        assert!(read.as_mut().poll(&mut cx).is_pending());
        if accept {
            held.said_yes().unwrap();
        } else {
            held.said_no().unwrap();
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(count.0.load(Ordering::SeqCst), 0);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn plain_read_keeps_the_callers_flags_and_sees_immediate_eof() {
    use std::os::fd::AsRawFd;
    let (mut held, other, mut writer) = pipe(Settings::default());
    let flags = || unsafe { libc::fcntl(other.as_raw_fd(), libc::F_GETFL) };
    let before = flags();
    writer.write_all(b"a").unwrap();
    drop(writer);
    assert_eq!(held.read_u8().await.unwrap(), b'a');
    held.said_yes().unwrap();
    let n = tokio::time::timeout(Duration::from_secs(2), held.read(&mut [0])).await.unwrap().unwrap();
    assert_eq!(n, 0);
    assert_eq!(flags(), before);
}

#[cfg(target_os = "linux")]
mod edge;
