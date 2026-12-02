//! The TPM Base Services of Windows (`tbs.dll`, Windows Vista and later):
//! `Tbsi_Context_Create` for a context of a TPM 2.0, `Tbsip_Submit_Command`
//! for each command, `Tbsip_Cancel_Commands` past the time limit,
//! `Tbsip_Context_Close` when the context closes, and `Tbsi_GetDeviceInfo`
//! for the probe. The transport `Tbs` loads `tbs.dll` from System32 when it
//! first opens or probes (`LoadLibraryExW`, `GetProcAddress`), not when the
//! process starts: a Windows with no `tbs.dll` runs the binary, and the
//! open says `Unavailable`.
//!
//! `Tbsip_Submit_Command` waits for the TPM with no time limit that the
//! caller sets. So [`Bounded`] runs each command on a thread of its own for
//! [`Limits::command`]; past it, it cancels the command, waits [`GRACE`]
//! more, and takes no more commands. A command that a cancel does not end
//! leaves its thread behind, and the context closes when that thread ends.
//!
//! The map of the codes of TBS to a [`Failure`] ([`failure`], [`name`]),
//! the read of the probe ([`probe_of`]) and [`Bounded`] over a
//! [`Context`] are on each system, so that their tests run on each host;
//! the transport `Tbs` is on Windows alone.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

use super::bound::{Limits, broken, host};
use super::{Transport, check_command};

/// The codes of TBS (`tbs.h`, `winerror.h`), as `windows-sys` gives them
/// in `Win32::Foundation`: the Windows build checks each one against it.
pub const TBS_E_INTERNAL_ERROR: u32 = 0x8028_4001;
pub const TBS_E_BAD_PARAMETER: u32 = 0x8028_4002;
pub const TBS_E_INVALID_OUTPUT_POINTER: u32 = 0x8028_4003;
pub const TBS_E_INVALID_CONTEXT: u32 = 0x8028_4004;
pub const TBS_E_INSUFFICIENT_BUFFER: u32 = 0x8028_4005;
pub const TBS_E_IOERROR: u32 = 0x8028_4006;
pub const TBS_E_INVALID_CONTEXT_PARAM: u32 = 0x8028_4007;
pub const TBS_E_SERVICE_NOT_RUNNING: u32 = 0x8028_4008;
pub const TBS_E_TOO_MANY_TBS_CONTEXTS: u32 = 0x8028_4009;
pub const TBS_E_TOO_MANY_RESOURCES: u32 = 0x8028_400A;
pub const TBS_E_SERVICE_START_PENDING: u32 = 0x8028_400B;
pub const TBS_E_PPI_NOT_SUPPORTED: u32 = 0x8028_400C;
pub const TBS_E_COMMAND_CANCELED: u32 = 0x8028_400D;
pub const TBS_E_BUFFER_TOO_LARGE: u32 = 0x8028_400E;
pub const TBS_E_TPM_NOT_FOUND: u32 = 0x8028_400F;
pub const TBS_E_SERVICE_DISABLED: u32 = 0x8028_4010;
pub const TBS_E_NO_EVENT_LOG: u32 = 0x8028_4011;
pub const TBS_E_ACCESS_DENIED: u32 = 0x8028_4012;
pub const TBS_E_PROVISIONING_NOT_ALLOWED: u32 = 0x8028_4013;
pub const TBS_E_PPI_FUNCTION_UNSUPPORTED: u32 = 0x8028_4014;
pub const TBS_E_OWNERAUTH_NOT_FOUND: u32 = 0x8028_4015;
pub const TBS_E_PROVISIONING_INCOMPLETE: u32 = 0x8028_4016;

/// Each code: its name, its class and its words.
const CODES: [(u32, &str, Class, &str); 22] = [
    (TBS_E_INTERNAL_ERROR, "TBS_E_INTERNAL_ERROR", Class::Internal, "an internal error of TBS"),
    (TBS_E_BAD_PARAMETER, "TBS_E_BAD_PARAMETER", Class::Usage, "a parameter is not correct"),
    (TBS_E_INVALID_OUTPUT_POINTER, "TBS_E_INVALID_OUTPUT_POINTER", Class::Internal, "an output pointer is not correct"),
    (TBS_E_INVALID_CONTEXT, "TBS_E_INVALID_CONTEXT", Class::Usage, "the context is not correct"),
    (TBS_E_INSUFFICIENT_BUFFER, "TBS_E_INSUFFICIENT_BUFFER", Class::Protocol, "the response is larger than 4096 bytes"),
    (TBS_E_IOERROR, "TBS_E_IOERROR", Class::Unavailable, "an error of I/O between TBS and the TPM"),
    (TBS_E_INVALID_CONTEXT_PARAM, "TBS_E_INVALID_CONTEXT_PARAM", Class::Unsupported, "TBS has no context of a TPM 2.0"),
    (
        TBS_E_SERVICE_NOT_RUNNING,
        "TBS_E_SERVICE_NOT_RUNNING",
        Class::Unavailable,
        "no TPM: the service TBS does not run",
    ),
    (TBS_E_TOO_MANY_TBS_CONTEXTS, "TBS_E_TOO_MANY_TBS_CONTEXTS", Class::TempFail, "too many contexts are open"),
    (TBS_E_TOO_MANY_RESOURCES, "TBS_E_TOO_MANY_RESOURCES", Class::TempFail, "the context holds too many resources"),
    (TBS_E_SERVICE_START_PENDING, "TBS_E_SERVICE_START_PENDING", Class::TempFail, "the service TBS starts"),
    (TBS_E_PPI_NOT_SUPPORTED, "TBS_E_PPI_NOT_SUPPORTED", Class::Unsupported, "no interface of physical presence"),
    (TBS_E_COMMAND_CANCELED, "TBS_E_COMMAND_CANCELED", Class::TempFail, "the command was cancelled"),
    (TBS_E_BUFFER_TOO_LARGE, "TBS_E_BUFFER_TOO_LARGE", Class::Usage, "the command is too large"),
    (TBS_E_TPM_NOT_FOUND, "TBS_E_TPM_NOT_FOUND", Class::Unavailable, "no TPM: TBS found no TPM 2.0"),
    (TBS_E_SERVICE_DISABLED, "TBS_E_SERVICE_DISABLED", Class::Unavailable, "no TPM: the service TBS is disabled"),
    (TBS_E_NO_EVENT_LOG, "TBS_E_NO_EVENT_LOG", Class::Unavailable, "no event log"),
    (TBS_E_ACCESS_DENIED, "TBS_E_ACCESS_DENIED", Class::Permission, "this user may not send the command"),
    (
        TBS_E_PROVISIONING_NOT_ALLOWED,
        "TBS_E_PROVISIONING_NOT_ALLOWED",
        Class::Permission,
        "provisioning is not allowed",
    ),
    (TBS_E_PPI_FUNCTION_UNSUPPORTED, "TBS_E_PPI_FUNCTION_UNSUPPORTED", Class::Unsupported, "no such physical presence"),
    (TBS_E_OWNERAUTH_NOT_FOUND, "TBS_E_OWNERAUTH_NOT_FOUND", Class::Unavailable, "no authorization of the owner"),
    (TBS_E_PROVISIONING_INCOMPLETE, "TBS_E_PROVISIONING_INCOMPLETE", Class::Unavailable, "the TPM is not provisioned"),
];

/// The name of a code of TBS, when the table knows it.
pub fn name(code: u32) -> Option<&'static str> {
    CODES.iter().find(|c| c.0 == code).map(|c| c.1)
}

/// The failure of the call `call` that gave the code `code`: the class of
/// its meaning (`Unavailable` for no TPM and for a code that the table does
/// not know, `Permission` for a refusal), its words, its name and its
/// number.
pub fn failure(call: &str, code: u32) -> Failure {
    let text = match CODES.iter().find(|c| c.0 == code) {
        Some(&(_, name, class, words)) => {
            return Failure::new(Stage::Host, class, format!("{call} of TBS: {words} ({name}, {code:#010x})"));
        }
        None => format!("{call} of TBS gave the code {code:#010x}"),
    };
    Failure::new(Stage::Host, Class::Unavailable, text)
}

/// The time that a cancelled command has to end before its thread is left
/// behind.
pub const GRACE: Duration = Duration::from_secs(5);

/// The name of the transport in its failures.
const NAME: &str = "TBS";

/// What `Tbsi_GetDeviceInfo` says of the TPM of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// No TPM that TBS gives: the words say why.
    NoTpm(String),
    /// A TPM 1.2 alone: the keys of this crate need a TPM 2.0.
    Tpm12,
    /// A TPM 2.0.
    Tpm20,
}

/// The codes of `Tbsi_GetDeviceInfo` that say that the host has no TPM.
const NO_TPM: [u32; 3] = [TBS_E_TPM_NOT_FOUND, TBS_E_SERVICE_NOT_RUNNING, TBS_E_SERVICE_DISABLED];

/// The probe of the code of `Tbsi_GetDeviceInfo` and of the field
/// `tpmVersion` of its `TPM_DEVICE_INFO` (1 or 2). Another code is the
/// failure of [`failure`], and a version that is not 1 or 2 is `Protocol`.
pub fn probe_of(code: u32, version: u32) -> Result<Probe, Failure> {
    if NO_TPM.contains(&code) {
        return Ok(Probe::NoTpm(failure("Tbsi_GetDeviceInfo", code).text().to_string()));
    }
    if code != 0 {
        return Err(failure("Tbsi_GetDeviceInfo", code));
    }
    match version {
        1 => Ok(Probe::Tpm12),
        2 => Ok(Probe::Tpm20),
        other => Err(host(Class::Protocol, format!("TBS says a TPM of the version {other}, which is not 1 or 2"))),
    }
}

/// A context of TBS as [`Bounded`] uses it. The Windows transport `Tbs`
/// gives one; a test gives its own. `cancel` is called from another thread
/// while `submit` waits, as `Tbsip_Cancel_Commands` is.
pub trait Context: Send + Sync + 'static {
    /// One whole command, and its whole response.
    fn submit(&self, command: &[u8]) -> Result<Vec<u8>, Failure>;
    /// End the command that waits, if one does.
    fn cancel(&self);
}

/// A transport over a [`Context`] with a time limit on each command. After
/// a command that did not answer in time, or whose thread failed, the
/// transport lets go of its context and refuses each next command with the
/// class `Unavailable`, as the state of the context is not known.
pub struct Bounded<C: Context> {
    context: Option<Arc<C>>,
    limits: Limits,
    grace: Duration,
}

impl<C: Context> Bounded<C> {
    /// The transport over `context`, with [`GRACE`].
    pub fn new(context: C, limits: Limits) -> Bounded<C> {
        Bounded { context: Some(Arc::new(context)), limits, grace: GRACE }
    }

    /// The same transport with another grace after a cancel.
    pub fn with_grace(mut self, grace: Duration) -> Bounded<C> {
        self.grace = grace;
        self
    }

    /// Whether a command broke the transport.
    pub fn is_broken(&self) -> bool {
        self.context.is_none()
    }
}

impl<C: Context> Transport for Bounded<C> {
    fn submit(&mut self, command: &[u8]) -> Result<Vec<u8>, Failure> {
        let Some(context) = self.context.clone() else { return Err(broken(NAME)) };
        check_command(command)?;
        let (cancelling, command) = (context.clone(), command.to_vec());
        let ended = run(self.limits.command, self.grace, move || context.submit(&command), move || cancelling.cancel());
        let why = match ended {
            Ok(answer) => return answer,
            Err(Ended::NoThread(e)) => {
                return Err(Failure::caused(Stage::Host, Class::Unavailable, "no thread for the command of TBS", e));
            }
            Err(Ended::Failed) => {
                host(Class::Internal, format!("the thread of the command of {NAME} failed; it is closed"))
            }
            Err(Ended::Late) => host(
                Class::Timeout,
                format!(
                    "{NAME} did not answer in {} ms; the command was cancelled and the context is closed",
                    self.limits.command.as_millis()
                ),
            ),
        };
        // The context closes when the thread of the command lets go of it.
        self.context = None;
        Err(why)
    }
}

/// How a bounded command ended with no value.
#[derive(Debug)]
enum Ended {
    /// The system gave no thread: the command was not sent.
    NoThread(std::io::Error),
    /// The thread of the command ended with no value (a panic).
    Failed,
    /// The command did not answer in its time.
    Late,
}

/// The value of `work`, run on a thread of its own for `limit` at most.
/// Past it, `cancel` runs once and the work has `grace` more to end; then
/// its thread is left behind, never waited for. Either way the command did
/// not answer in its time.
fn run<T: Send + 'static>(
    limit: Duration,
    grace: Duration,
    work: impl FnOnce() -> T + Send + 'static,
    cancel: impl FnOnce(),
) -> Result<T, Ended> {
    let (sender, answer) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("pod-tpm-tbs".into())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(Ended::NoThread)?;
    match answer.recv_timeout(limit) {
        Ok(done) => return Ok(done),
        Err(RecvTimeoutError::Disconnected) => return Err(Ended::Failed),
        Err(RecvTimeoutError::Timeout) => {}
    }
    cancel();
    // What the cancelled command answers is not used: its time is over.
    let _ = answer.recv_timeout(grace);
    Err(Ended::Late)
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::Tbs;
