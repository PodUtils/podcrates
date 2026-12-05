//! The tests that need the vsock of the kernel. Each runs where the kernel
//! has the loopback transport (`vsock_loopback`: a bind to `LOCAL_CID`),
//! and else prints why it skips and passes.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::super::linux::{failure, sockaddr};
use super::*;

const LIMIT: Duration = Duration::from_secs(5);

/// The class of each error of the kernel that a connect meets.
#[test]
fn each_error_of_the_kernel_has_its_class() {
    let cases = [
        (libc::EAFNOSUPPORT, Class::Unsupported),
        (libc::ESOCKTNOSUPPORT, Class::Unsupported),
        (libc::ENODEV, Class::Unavailable),
        (libc::EHOSTUNREACH, Class::Unavailable),
        (libc::ECONNRESET, Class::Unavailable),
        (libc::ECONNREFUSED, Class::Unavailable),
        (libc::ETIMEDOUT, Class::Timeout),
        (libc::EACCES, Class::Refused),
    ];
    for (errno, class) in cases {
        let f = failure("the connect to vsock://3:22".into(), io::Error::from_raw_os_error(errno));
        assert_eq!((f.class, f.stage), (class, Stage::Connect), "errno {errno}: {f}");
        assert!(f.chain().starts_with("the connect to vsock://3:22"), "{}", f.chain());
    }
}

/// A listener of the loopback transport on a port that the kernel gives,
/// or why there is none.
fn listener() -> Result<(OwnedFd, u32), String> {
    // SAFETY: socket(2) with constant arguments; the descriptor is owned below.
    let fd = unsafe { libc::socket(libc::AF_VSOCK, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(format!("no AF_VSOCK socket: {}", io::Error::last_os_error()));
    }
    // SAFETY: a new descriptor that nothing else owns.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut sa = sockaddr(VsockAddr::new(LOCAL_CID, ANY));
    let mut size = size_of::<libc::sockaddr_vm>() as libc::socklen_t;
    // SAFETY: `sa` is a sockaddr_vm of `size` bytes, alive for each call.
    unsafe {
        if libc::bind(fd.as_raw_fd(), (&raw const sa).cast(), size) != 0 {
            return Err(format!("no bind to the local CID 1 (no vsock_loopback): {}", io::Error::last_os_error()));
        }
        if libc::listen(fd.as_raw_fd(), 4) != 0 {
            return Err(format!("no listen: {}", io::Error::last_os_error()));
        }
        if libc::getsockname(fd.as_raw_fd(), (&raw mut sa).cast(), &mut size) != 0 {
            return Err(format!("no getsockname: {}", io::Error::last_os_error()));
        }
    }
    Ok((fd, sa.svm_port))
}

/// Accept one stream, read it to its end, and write back what came.
fn echo_once(listener: OwnedFd) -> std::thread::JoinHandle<io::Result<Vec<u8>>> {
    std::thread::spawn(move || {
        // SAFETY: accept(2) on a listening socket; no address is asked.
        let fd = unsafe { libc::accept(listener.as_raw_fd(), std::ptr::null_mut(), std::ptr::null_mut()) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new descriptor that nothing else owns.
        let mut peer = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        let mut got = Vec::new();
        io::Read::read_to_end(&mut peer, &mut got)?;
        io::Write::write_all(&mut peer, &got)?;
        Ok(got)
    })
}

fn skip(why: &str) {
    eprintln!("skip: the vsock loopback test needs the kernel module vsock_loopback: {why}");
}

/// A stream to the local CID: the bytes go, the write half closes alone,
/// and the answer still comes back after that half-close.
#[tokio::test]
async fn a_stream_to_the_local_cid_carries_bytes_and_closes_its_write_half() {
    let (fd, port) = match listener() {
        Ok(l) => l,
        Err(why) => return skip(&why),
    };
    probe().expect("probe");
    let server = echo_once(fd);
    let mut stream = connect(VsockAddr::new(LOCAL_CID, port), LIMIT).await.expect("connect");
    stream.write_all(b"ping over vsock").await.expect("write");
    stream.shutdown().await.expect("half-close");
    let mut back = Vec::new();
    stream.read_to_end(&mut back).await.expect("read");
    assert_eq!(back, b"ping over vsock");
    assert_eq!(server.join().expect("thread").expect("echo"), b"ping over vsock");
}

/// The two halves of a split work on their own.
#[tokio::test]
async fn the_halves_of_a_stream_work_on_their_own() {
    let (fd, port) = match listener() {
        Ok(l) => l,
        Err(why) => return skip(&why),
    };
    let server = echo_once(fd);
    let (mut read, mut write) = connect(VsockAddr::new(LOCAL_CID, port), LIMIT).await.expect("connect").into_split();
    let reader = tokio::spawn(async move {
        let mut back = Vec::new();
        read.read_to_end(&mut back).await.map(|_| back)
    });
    write.write_all(b"half").await.expect("write");
    write.shutdown().await.expect("half-close");
    assert_eq!(reader.await.expect("task").expect("read"), b"half");
    server.join().expect("thread").expect("echo");
}

/// A port of the local CID with no listener: the peer resets the connect
/// at once, so the class is `Unavailable` and never `Timeout`.
#[tokio::test]
async fn a_port_with_no_listener_is_unavailable() {
    let (fd, port) = match listener() {
        Ok(l) => l,
        Err(why) => return skip(&why),
    };
    // The port of a closed listener has no listener now.
    drop(fd);
    let f = connect(VsockAddr::new(LOCAL_CID, port), LIMIT).await.err().expect("a refused connect");
    assert_eq!(f.class, Class::Unavailable, "{}", f.chain());
    assert!(f.chain().contains(&format!("vsock://1:{port}")), "{}", f.chain());
}
