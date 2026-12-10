use std::io::Cursor;
use std::net::Ipv4Addr;
use std::os::unix::net::{UnixListener, UnixStream};
use std::thread;

use super::*;
use crate::guard::tests::{colab_host, udp4};
use crate::guard::{Options, verdict};

fn framed(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in frames {
        write_frame(&mut out, f).unwrap();
    }
    out
}

#[test]
fn a_frame_round_trips_and_the_end_of_the_stream_is_clean() {
    let bytes = framed(&[vec![1, 2, 3], vec![], vec![9; 1500]]);
    assert_eq!(&bytes[..7], &[0, 0, 0, 3, 1, 2, 3]);
    let mut r = Cursor::new(bytes);
    let mut buf = Vec::new();
    assert!(read_frame(&mut r, &mut buf).unwrap());
    assert_eq!(buf, [1, 2, 3]);
    assert!(read_frame(&mut r, &mut buf).unwrap());
    assert!(buf.is_empty());
    assert!(read_frame(&mut r, &mut buf).unwrap());
    assert_eq!(buf.len(), 1500);
    assert!(!read_frame(&mut r, &mut buf).unwrap());
}

#[test]
fn a_cut_frame_and_a_frame_too_large_are_errors() {
    let mut buf = Vec::new();
    let cut = read_frame(&mut Cursor::new(vec![0, 0, 0, 8, 1, 2]), &mut buf).unwrap_err();
    assert_eq!(cut.kind(), io::ErrorKind::UnexpectedEof);
    let cut = read_frame(&mut Cursor::new(vec![0, 0]), &mut buf).unwrap_err();
    assert_eq!(cut.kind(), io::ErrorKind::UnexpectedEof);
    let big = ((MAX_FRAME + 1) as u32).to_be_bytes();
    let err = read_frame(&mut Cursor::new(big.to_vec()), &mut buf).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(write_frame(&mut Vec::new(), &vec![0; MAX_FRAME + 1]).is_err());
}

/// QEMU's side of the guest frames, the pump on a thread, and QEMU's side of
/// the frames to the network: two socket pairs.
#[test]
fn the_pump_forwards_the_frames_that_pass_over_two_socket_pairs() {
    let (mut qemu_out, pump_in) = UnixStream::pair().unwrap();
    let (pump_out, mut qemu_in) = UnixStream::pair().unwrap();
    let host = colab_host();
    let options = Options::default();
    let pump = thread::spawn(move || {
        let mut drops = Vec::new();
        let stats = pump(pump_in, pump_out, |f| verdict(f, &host, &options), |_, r| drops.push(r)).unwrap();
        (stats, drops)
    });
    let to = |a: [u8; 4], port| udp4(Ipv4Addr::from(a), port);
    let sent = [
        to([1, 1, 1, 1], 443),
        to([127, 0, 0, 1], 8888),
        to([10, 0, 2, 3], 53),
        to([172, 28, 0, 12], 8080),
        to([10, 0, 2, 2], 22),
        to([8, 8, 8, 8], 53),
    ];
    qemu_out.write_all(&framed(&sent)).unwrap();
    drop(qemu_out);
    let (stats, drops) = pump.join().unwrap();
    assert_eq!(stats, PumpStats { passed: 2, dns: 1, dropped: 3 });
    assert_eq!(drops, [Reason::Loopback, Reason::HostAddress, Reason::Network]);
    let mut got = Vec::new();
    let mut buf = Vec::new();
    while read_frame(&mut qemu_in, &mut buf).unwrap() {
        got.push(buf.clone());
    }
    assert_eq!(got, [sent[0].clone(), sent[2].clone(), sent[5].clone()]);
}

#[test]
fn the_pump_stops_on_a_write_to_a_closed_network() {
    let (mut qemu_out, pump_in) = UnixStream::pair().unwrap();
    let (pump_out, qemu_in) = UnixStream::pair().unwrap();
    drop(qemu_in);
    let pump = thread::spawn(move || pump(pump_in, pump_out, |_| Verdict::Pass, |_, _| {}));
    // The write can fail when the pump has already stopped.
    let _ = qemu_out.write_all(&framed(&[vec![0; 64]]));
    assert!(pump.join().unwrap().is_err());
}

#[test]
fn serve_takes_the_two_chardevs_of_qemu_on_two_listeners() {
    let dir = std::env::temp_dir().join(format!("pod-netstack-guard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (out_path, in_path) = (dir.join("guard-out.sock"), dir.join("guard-in.sock"));
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&in_path);
    let outdev = UnixListener::bind(&out_path).unwrap();
    let indev = UnixListener::bind(&in_path).unwrap();
    let host = colab_host();
    let options = Options::default();
    let peer = thread::spawn(move || serve(&outdev, &indev, |f| verdict(f, &host, &options), |_, _| {}).unwrap());
    // QEMU connects to the indev first here: the order does not matter.
    let mut qemu_in = UnixStream::connect(&in_path).unwrap();
    let mut qemu_out = UnixStream::connect(&out_path).unwrap();
    let sent = [udp4(Ipv4Addr::new(127, 0, 0, 1), 8888), udp4(Ipv4Addr::new(9, 9, 9, 9), 53)];
    qemu_out.write_all(&framed(&sent)).unwrap();
    drop(qemu_out);
    assert_eq!(peer.join().unwrap(), PumpStats { passed: 1, dns: 0, dropped: 1 });
    let mut buf = Vec::new();
    assert!(read_frame(&mut qemu_in, &mut buf).unwrap());
    assert_eq!(buf, sent[1]);
    assert!(!read_frame(&mut qemu_in, &mut buf).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}
