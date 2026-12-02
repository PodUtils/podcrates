//! The map of the codes of the TBS of Windows to a failure, the read of its
//! probe and the bound of a command over a context of the test: they run
//! on each host. The test of the TBS of this host runs on Windows alone,
//! and skips with its reason when the host has no TPM 2.0.
#![cfg(feature = "tbs")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pod_core::{Class, Failure, Stage};
use pod_tpm::Transport;
use pod_tpm::transport::Limits;
use pod_tpm::transport::tbs::{self, Bounded, Probe};

#[test]
fn each_tbs_code_has_the_class_of_its_meaning() {
    let cases = [
        (tbs::TBS_E_TPM_NOT_FOUND, Class::Unavailable),
        (tbs::TBS_E_SERVICE_NOT_RUNNING, Class::Unavailable),
        (tbs::TBS_E_SERVICE_DISABLED, Class::Unavailable),
        (tbs::TBS_E_ACCESS_DENIED, Class::Permission),
        (tbs::TBS_E_SERVICE_START_PENDING, Class::TempFail),
        (tbs::TBS_E_TOO_MANY_TBS_CONTEXTS, Class::TempFail),
        (tbs::TBS_E_TOO_MANY_RESOURCES, Class::TempFail),
        (tbs::TBS_E_COMMAND_CANCELED, Class::TempFail),
        (tbs::TBS_E_INSUFFICIENT_BUFFER, Class::Protocol),
        (tbs::TBS_E_BUFFER_TOO_LARGE, Class::Usage),
        (tbs::TBS_E_BAD_PARAMETER, Class::Usage),
        (tbs::TBS_E_INVALID_CONTEXT, Class::Usage),
        (tbs::TBS_E_INVALID_CONTEXT_PARAM, Class::Unsupported),
        (tbs::TBS_E_IOERROR, Class::Unavailable),
        (tbs::TBS_E_INTERNAL_ERROR, Class::Internal),
        (0x8028_4099, Class::Unavailable),
    ];
    for (code, class) in cases {
        let failure = tbs::failure("Tbsip_Submit_Command", code);
        assert_eq!(failure.class, class, "{code:#x}: {failure}");
        assert_eq!(failure.stage, Stage::Host, "{code:#x}");
    }
}

#[test]
fn a_tbs_code_says_its_call_its_name_and_its_number() {
    let text = tbs::failure("Tbsi_Context_Create", tbs::TBS_E_TPM_NOT_FOUND).to_string();
    assert!(text.contains("Tbsi_Context_Create"), "{text}");
    assert!(text.contains("TBS_E_TPM_NOT_FOUND"), "{text}");
    assert!(text.contains("0x8028400f"), "{text}");
    assert!(text.contains("no TPM"), "{text}");
}

#[test]
fn an_unknown_tbs_code_keeps_its_number() {
    assert_eq!(tbs::name(0x8028_4099), None);
    let text = tbs::failure("Tbsip_Submit_Command", 0x8028_4099).to_string();
    assert!(text.contains("0x80284099"), "{text}");
}

#[test]
fn each_known_tbs_code_has_a_name() {
    for code in 0x8028_4001..=0x8028_4016u32 {
        let name = tbs::name(code).unwrap_or_else(|| panic!("{code:#x} has no name"));
        assert!(name.starts_with("TBS_E_"), "{code:#x}: {name}");
    }
}

#[cfg(windows)]
#[test]
fn the_tbs_of_this_host_answers() {
    match tbs::Tbs::probe() {
        Ok(tbs::Probe::Tpm20) => {}
        Ok(other) => {
            pod_testkit::host::skip_line(&format!("this host has no TPM 2.0: {other:?}"));
            return;
        }
        Err(e) => panic!("{e}"),
    }
    let mut tpm = match tbs::Tbs::open(pod_tpm::transport::Limits::default()) {
        Ok(tpm) => tpm,
        Err(e) if e.class == Class::Unavailable => {
            pod_testkit::host::skip_line(&format!("this host has no TPM: {e}"));
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let caps = pod_tpm::flow::pcr::capabilities(&mut tpm).expect("the capabilities");
    assert!(caps.manufacturer.is_some(), "no manufacturer");
}

/// No TPM, a TPM 1.2 alone and a TPM 2.0 are three answers of the probe;
/// another code is its failure, and a version that is not 1 or 2 is
/// `Protocol`.
#[test]
fn the_probe_tells_no_tpm_a_tpm_1_2_and_a_tpm_2_0_apart() {
    assert_eq!(tbs::probe_of(0, 2).unwrap(), Probe::Tpm20);
    assert_eq!(tbs::probe_of(0, 1).unwrap(), Probe::Tpm12);
    for code in [tbs::TBS_E_TPM_NOT_FOUND, tbs::TBS_E_SERVICE_NOT_RUNNING, tbs::TBS_E_SERVICE_DISABLED] {
        let Probe::NoTpm(why) = tbs::probe_of(code, 0).unwrap() else { panic!("{code:#x}: a TPM") };
        assert!(why.contains("Tbsi_GetDeviceInfo") && why.contains("no TPM"), "{why}");
    }
    assert_eq!(tbs::probe_of(tbs::TBS_E_ACCESS_DENIED, 0).unwrap_err().class, Class::Permission);
    assert_eq!(tbs::probe_of(0, 3).unwrap_err().class, Class::Protocol);
}

/// A command of the header alone (TPM2_GetCapability's code; the context
/// of the test does not read it).
const COMMAND: [u8; 10] = [0x80, 0x01, 0, 0, 0, 10, 0, 0, 0x01, 0x7a];

/// What the context of the test does with a command.
#[derive(Clone, Copy)]
enum Act {
    /// Answers at once.
    Answer,
    /// Waits until a cancel, as `Tbsip_Submit_Command` does for a TPM that
    /// does not answer.
    UntilCancel,
    /// Waits 3 s, and a cancel does not end it.
    Never,
    /// Its thread panics.
    Panic,
}

/// A context of TBS of the test: what it does, and whether it was cancelled.
struct Script {
    act: Act,
    cancelled: Arc<AtomicBool>,
    stop: Mutex<Sender<()>>,
    stopped: Mutex<Receiver<()>>,
}

impl Script {
    fn new(act: Act) -> (Script, Arc<AtomicBool>) {
        let (stop, stopped) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let script = Script { act, cancelled: cancelled.clone(), stop: Mutex::new(stop), stopped: Mutex::new(stopped) };
        (script, cancelled)
    }
}

impl tbs::Context for Script {
    fn submit(&self, command: &[u8]) -> Result<Vec<u8>, Failure> {
        match self.act {
            Act::Answer => Ok(command.to_vec()),
            Act::UntilCancel => {
                let _ = self.stopped.lock().unwrap().recv_timeout(Duration::from_secs(30));
                Err(tbs::failure("Tbsip_Submit_Command", tbs::TBS_E_COMMAND_CANCELED))
            }
            Act::Never => {
                std::thread::sleep(Duration::from_secs(3));
                Ok(Vec::new())
            }
            Act::Panic => panic!("planted"),
        }
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let _ = self.stop.lock().unwrap().send(());
    }
}

fn limits(ms: u64) -> Limits {
    Limits { command: Duration::from_millis(ms) }
}

/// A command that answers in time gives its answer, with no cancel, and the
/// transport takes the next one.
#[test]
fn a_command_that_answers_in_time_gives_its_answer() {
    let (script, cancelled) = Script::new(Act::Answer);
    let mut tbs = Bounded::new(script, limits(5000));
    assert_eq!(tbs.submit(&COMMAND).unwrap(), COMMAND);
    assert_eq!(tbs.submit(&COMMAND).unwrap(), COMMAND);
    assert!(!cancelled.load(Ordering::SeqCst), "no cancel for a command that answered");
    assert!(!tbs.is_broken());
    // A command out of its bounds is refused before it is sent, and breaks
    // nothing.
    assert_eq!(tbs.submit(&COMMAND[..9]).unwrap_err().class, Class::Usage);
    assert!(!tbs.is_broken());
}

/// A command past its time is cancelled; the cancel ends its wait, as
/// `Tbsip_Cancel_Commands` ends that of `Tbsip_Submit_Command`. The
/// transport then takes no more commands.
#[test]
fn a_late_command_is_cancelled_and_the_context_takes_no_more() {
    let (script, cancelled) = Script::new(Act::UntilCancel);
    let mut tbs = Bounded::new(script, limits(100));
    let start = Instant::now();
    let late = tbs.submit(&COMMAND).unwrap_err();
    assert_eq!((late.stage, late.class), (Stage::Host, Class::Timeout), "{late}");
    assert!(late.text().contains("did not answer in 100 ms") && late.text().contains("cancelled"), "{late}");
    assert!(cancelled.load(Ordering::SeqCst));
    assert!(start.elapsed() < Duration::from_secs(5), "the cancel ended the wait: {:?}", start.elapsed());
    assert!(tbs.is_broken());
    let next = tbs.submit(&COMMAND).unwrap_err();
    assert_eq!(next.class, Class::Unavailable, "{next}");
    assert!(next.text().contains("broke on an earlier command"), "{next}");
}

/// A command that a cancel does not end is left behind after the grace:
/// the caller never waits for it.
#[test]
fn a_command_that_never_ends_is_left_behind() {
    let (script, cancelled) = Script::new(Act::Never);
    let mut tbs = Bounded::new(script, limits(50)).with_grace(Duration::from_millis(50));
    let start = Instant::now();
    assert_eq!(tbs.submit(&COMMAND).unwrap_err().class, Class::Timeout);
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    assert!(cancelled.load(Ordering::SeqCst));
}

/// A command whose thread fails says so, is not taken for an answer, and
/// breaks the transport.
#[test]
fn a_failed_thread_is_no_answer() {
    let (script, _) = Script::new(Act::Panic);
    let mut tbs = Bounded::new(script, limits(5000));
    let failed = tbs.submit(&COMMAND).unwrap_err();
    assert_eq!(failed.class, Class::Internal, "{failed}");
    assert!(failed.text().contains("failed"), "{failed}");
    assert!(tbs.is_broken());
}
