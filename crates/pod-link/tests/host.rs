//! The probe of the host and the kind of a refusal of the host (T-3055,
//! T-3056; PodUtils/podnet#950). A filter of system calls on the thread of
//! a test makes the host refuse `connect` or `bind` with `EACCES`, as the
//! labs `connect-denied` and `bind-denied` of `pod-lab` do.

#![cfg(all(feature = "tcp", any(target_os = "linux", target_os = "android")))]

mod common;

use std::io;
use std::sync::Arc;

use common::tcp::{Direct, carrier};
use pod_link::{Carrier, CarrierErrorKind, Step, available_with_probe, probe_host};

/// Run `body` on a thread that has the filter for `nr`. False when the host
/// refuses a filter, and the test says SKIP.
fn on_host_that_refuses(test: &str, nr: libc::c_long, body: impl FnOnce() + Send + 'static) {
    let ran = std::thread::spawn(move || {
        if !common::hosts::refuse_on_this_thread(nr) {
            return false;
        }
        body();
        true
    })
    .join()
    .expect("the thread of the filter");
    if !ran {
        println!("SKIP: {test}: the host refuses a seccomp filter");
    }
}

fn errno(result: &io::Result<()>) -> Option<i32> {
    result.as_ref().err().and_then(io::Error::raw_os_error)
}

#[test]
fn the_probe_of_this_host_passes_where_the_host_allows_the_calls() {
    pod_testkit::need_loopback!();
    for (step, result) in probe_host() {
        assert!(result.is_ok(), "{step}: {result:?}");
    }
    let tcp = carrier(1, Arc::new(Direct::default()), &[]);
    available_with_probe(&tcp).expect("the carrier on a host with a loopback");
}

/// `available` makes sockets and connects to no port; the probe connects.
/// On a host that refuses each connect, the probe gives 69 with the errno
/// and the step.
#[test]
fn a_host_that_refuses_each_connect_fails_the_probe_with_its_errno() {
    on_host_that_refuses("a_host_that_refuses_each_connect", libc::SYS_connect, || {
        let tcp = carrier(1, Arc::new(Direct::default()), &[]);
        let results = probe_host();
        let of = |step| results.iter().find(|(s, _)| *s == step).map(|(_, r)| errno(r));
        assert_eq!(of(Step::TcpConnect), Some(Some(libc::EACCES)), "{results:?}");
        assert_eq!(of(Step::TcpBind), Some(None), "a bind is no connect: {results:?}");
        assert_eq!(of(Step::UdpBind), Some(None), "{results:?}");
        tcp.available().expect("`available` connects to no port");
        let e = available_with_probe(&tcp).expect_err("the probe connects");
        assert_eq!(e.kind, CarrierErrorKind::Unavailable, "{e}");
        assert_eq!(e.class().exit_code(), 69, "{e}");
        let line = e.to_string();
        assert!(
            line.starts_with("the tcp carrier: a TCP connect to the loopback: this host refuses the socket"),
            "{line}"
        );
        let source = std::error::Error::source(&e).and_then(|s| s.downcast_ref::<io::Error>());
        assert_eq!(source.and_then(io::Error::raw_os_error), Some(libc::EACCES));
    });
}

/// A step that fails on a host that refuses each bind: the listen steps.
#[test]
fn a_host_that_refuses_each_bind_fails_the_bind_steps_alone() {
    on_host_that_refuses("a_host_that_refuses_each_bind", libc::SYS_bind, || {
        let results = probe_host();
        let of = |step| results.iter().find(|(s, _)| *s == step).map(|(_, r)| errno(r));
        assert_eq!(of(Step::TcpBind), Some(Some(libc::EACCES)), "{results:?}");
        assert_eq!(of(Step::UdpBind), Some(Some(libc::EACCES)), "{results:?}");
        assert_eq!(of(Step::TcpConnect), Some(None), "a dial needs no bind: {results:?}");
        let tcp = carrier(1, Arc::new(Direct::default()), &[]);
        available_with_probe(&tcp).expect("a dial needs no bind");
    });
}

/// A dial that the host refuses (`EACCES` at the connect) is `Unavailable`
/// (69), not the `Refused` (77) of a refused peer.
#[test]
fn a_dial_that_the_host_refuses_is_unavailable_not_refused() {
    pod_testkit::need_loopback!();
    // A port number that the dial does not reach: the connect fails first.
    let key = common::tcp::id(1).public().hex();
    on_host_that_refuses("a_dial_that_the_host_refuses", libc::SYS_connect, move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let tcp = carrier(2, Arc::new(Direct::default()), &[]);
            let e = tcp.dial(&format!("{key}@127.0.0.1:9")).await.err().expect("the connect is refused");
            assert_eq!(e.kind, CarrierErrorKind::Unavailable, "{e}");
            assert_eq!(e.class().exit_code(), 69, "{e}");
            assert!(e.to_string().contains("this host refuses the socket"), "{e}");
        });
    });
}
