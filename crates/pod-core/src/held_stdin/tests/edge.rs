use super::*;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

#[tokio::test]
async fn packet_tails_survive_preview_commit_and_short_reads() {
    let mut fds = [-1; 2];
    assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_DIRECT | libc::O_CLOEXEC) }, 0);
    let reader = unsafe { File::from_raw_fd(fds[0]) };
    let mut writer = unsafe { File::from_raw_fd(fds[1]) };
    writer.write_all(b"first").unwrap();
    writer.write_all(b"second").unwrap();
    drop(writer);
    let mut held = HeldStdin::from_file(reader, Settings::default()).unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'f');
    held.said_yes().unwrap();
    let mut rest = Vec::new();
    let mut byte = [0];
    while held.read(&mut byte).await.unwrap() != 0 {
        rest.push(byte[0]);
    }
    assert_eq!(rest, b"irstsecond");
}

#[tokio::test]
async fn closed_writer_before_verdict() {
    for size in [0, 1, 4095, 4096, 65536, 1048576] {
        let (reader, mut writer) = io::pipe().unwrap();
        let capacity = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_SETPIPE_SZ, size.max(4096)) };
        if capacity < size {
            assert_eq!(io::Error::last_os_error().kind(), io::ErrorKind::PermissionDenied);
            eprintln!("cannot enlarge pipe for {size} bytes");
            continue;
        }
        let data: Vec<_> = (0u8..=250).cycle().take(size as usize).collect();
        writer.write_all(&data).unwrap();
        drop(writer);
        let file = File::from(OwnedFd::from(reader.try_clone().unwrap()));
        let mut held = HeldStdin::from_file(file, Settings { limit: data.len() + 1, ..Settings::default() }).unwrap();
        let mut seen = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), held.read_to_end(&mut seen)).await.unwrap().unwrap();
        assert_eq!(seen, data);
        held.said_yes().unwrap();
        assert_eq!(io::copy(&mut { reader }, &mut io::sink()).unwrap(), 0);
    }
}

#[tokio::test]
async fn splice_writer_and_pipe_without_reopen() {
    let (reader, writer) = io::pipe().unwrap();
    assert_eq!(unsafe { libc::fchmod(reader.as_raw_fd(), 0) }, 0);
    let path = format!("/proc/self/fd/{}", reader.as_raw_fd());
    if File::open(path).is_ok() {
        eprintln!("read permission override permits reopen");
    }
    let (source, mut send) = io::pipe().unwrap();
    send.write_all(b"splice").unwrap();
    assert_eq!(
        unsafe {
            libc::splice(source.as_raw_fd(), std::ptr::null_mut(), writer.as_raw_fd(), std::ptr::null_mut(), 6, 0)
        },
        6
    );
    let file = File::from(OwnedFd::from(reader));
    let mut held = HeldStdin::from_file(file, Settings::default()).unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b's');
    held.said_yes().unwrap();
    drop(writer);
    let mut rest = Vec::new();
    held.read_to_end(&mut rest).await.unwrap();
    assert_eq!(rest, b"plice");
}

#[tokio::test]
async fn another_process_takes_the_preview() {
    let (mut held, reader, mut writer) = pipe(Settings::default());
    writer.write_all(b"ab").unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'a');
    let out = std::process::Command::new("head").args(["-c", "1"]).stdin(reader).output().unwrap();
    assert_eq!(out.stdout, b"a");
    assert!(held.said_yes().is_err());
    assert!(!held.movement().taken);
}

#[tokio::test]
async fn append_after_file_preview() {
    let path = std::env::temp_dir().join(format!("held-append-{}", std::process::id()));
    let mut append = File::options().create_new(true).append(true).open(&path).unwrap();
    let file = File::options().read(true).append(true).open(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    append.write_all(b"a").unwrap();
    let mut held = HeldStdin::from_file(file, Settings::default()).unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'a');
    append.write_all(b"b").unwrap();
    held.said_yes().unwrap();
    assert_eq!(held.read_u8().await.unwrap(), b'b');
}

#[tokio::test]
async fn packet_after_stream_bytes_retains_its_last_byte() {
    let (mut held, _, mut writer) = pipe(Settings::default());
    held.said_yes().unwrap();
    writer.write_all(b"x").unwrap();
    assert_eq!(unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_SETFL, libc::O_DIRECT) }, 0);
    writer.write_all(&[7; libc::PIPE_BUF]).unwrap();
    drop(writer);
    let mut page = [0; libc::PIPE_BUF];
    held.read_exact(&mut page).await.unwrap();
    assert_eq!(page[0], b'x');
    assert_eq!(held.read_u8().await.unwrap(), 7);
}
