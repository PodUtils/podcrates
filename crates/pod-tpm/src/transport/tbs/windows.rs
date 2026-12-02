//! The transport `Tbs`: `tbs.dll` loaded from System32 at run time, its
//! functions by `GetProcAddress`, each command bounded by [`Bounded`].
//! `windows-sys` gives the types and the codes; no function of `tbs.dll`
//! is in the import table of the binary.

use core::ffi::c_void;
use std::sync::OnceLock;

use pod_core::{Class, Failure};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::TpmBaseServices as T;

use super::{Bounded, Context, Probe, failure, probe_of};
use crate::transport::Transport;
use crate::transport::bound::{Limits, host, response_size};
use crate::wire::MAX_RESPONSE;

// The codes of the table are those of windows-sys.
macro_rules! same {
    ($($name:ident),*) => { $(const _: () = assert!(super::$name == F::$name as u32);)* };
}
same!(
    TBS_E_INTERNAL_ERROR,
    TBS_E_BAD_PARAMETER,
    TBS_E_INVALID_OUTPUT_POINTER,
    TBS_E_INVALID_CONTEXT,
    TBS_E_INSUFFICIENT_BUFFER,
    TBS_E_IOERROR,
    TBS_E_INVALID_CONTEXT_PARAM,
    TBS_E_SERVICE_NOT_RUNNING,
    TBS_E_TOO_MANY_TBS_CONTEXTS,
    TBS_E_TOO_MANY_RESOURCES,
    TBS_E_SERVICE_START_PENDING,
    TBS_E_PPI_NOT_SUPPORTED,
    TBS_E_COMMAND_CANCELED,
    TBS_E_BUFFER_TOO_LARGE,
    TBS_E_TPM_NOT_FOUND,
    TBS_E_SERVICE_DISABLED,
    TBS_E_NO_EVENT_LOG,
    TBS_E_ACCESS_DENIED,
    TBS_E_PROVISIONING_NOT_ALLOWED,
    TBS_E_PPI_FUNCTION_UNSUPPORTED,
    TBS_E_OWNERAUTH_NOT_FOUND,
    TBS_E_PROVISIONING_INCOMPLETE
);

/// The bit `includeTpm20` of `TBS_CONTEXT_PARAMS2`.
const INCLUDE_TPM20: u32 = 1 << 2;

/// The functions of `tbs.dll`, as `tbs.h` declares them (and `windows-sys`
/// after it).
type Symbol = unsafe extern "system" fn() -> isize;
type ContextCreate = unsafe extern "system" fn(*const T::TBS_CONTEXT_PARAMS, *mut *mut c_void) -> u32;
type SubmitCommand = unsafe extern "system" fn(
    *const c_void,
    T::TBS_COMMAND_LOCALITY,
    T::TBS_COMMAND_PRIORITY,
    *const u8,
    u32,
    *mut u8,
    *mut u32,
) -> u32;
type ContextClose = unsafe extern "system" fn(*const c_void) -> u32;
type CancelCommands = unsafe extern "system" fn(*const c_void) -> u32;
type GetDeviceInfo = unsafe extern "system" fn(u32, *mut c_void) -> u32;

/// The functions of `tbs.dll`. The library stays loaded for the life of
/// the process: a context can live longer than its transport (the thread of
/// a late command holds it).
struct Api {
    create: ContextCreate,
    submit: SubmitCommand,
    close: ContextClose,
    cancel: CancelCommands,
    info: GetDeviceInfo,
}

/// Why `tbs.dll` gave no functions.
#[derive(Debug, Clone, Copy)]
enum Missing {
    /// System32 has no `tbs.dll`: this Windows has no TBS.
    Library,
    /// `tbs.dll` has no function of this name.
    Function(&'static str),
}

impl Missing {
    fn failure(self) -> Failure {
        match self {
            Missing::Library => host(Class::Unavailable, "no TPM: this Windows has no tbs.dll in System32"),
            Missing::Function(name) => host(Class::Unavailable, format!("no TPM: tbs.dll has no function {name}")),
        }
    }
}

/// `tbs.dll`, loaded once, or why not.
fn api() -> Result<&'static Api, Missing> {
    static API: OnceLock<Result<Api, Missing>> = OnceLock::new();
    API.get_or_init(load).as_ref().map_err(|missing| *missing)
}

fn load() -> Result<Api, Missing> {
    let name: Vec<u16> = "tbs.dll".encode_utf16().chain(Some(0)).collect();
    // SAFETY: a name that ends in NUL and no file handle. Only System32 is
    // searched, so no file of the working directory or of PATH is loaded.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), core::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(Missing::Library);
    }
    let symbol = |name: &'static str| -> Result<Symbol, Missing> {
        // SAFETY: a loaded module, and a name that ends in NUL.
        unsafe { GetProcAddress(module, name.as_ptr()) }.ok_or(Missing::Function(name.trim_end_matches('\0')))
    };
    // SAFETY: each pointer is the function of that name in `tbs.dll`, of the
    // type that `tbs.h` declares for it.
    unsafe {
        Ok(Api {
            create: core::mem::transmute::<Symbol, ContextCreate>(symbol("Tbsi_Context_Create\0")?),
            submit: core::mem::transmute::<Symbol, SubmitCommand>(symbol("Tbsip_Submit_Command\0")?),
            close: core::mem::transmute::<Symbol, ContextClose>(symbol("Tbsip_Context_Close\0")?),
            cancel: core::mem::transmute::<Symbol, CancelCommands>(symbol("Tbsip_Cancel_Commands\0")?),
            info: core::mem::transmute::<Symbol, GetDeviceInfo>(symbol("Tbsi_GetDeviceInfo\0")?),
        })
    }
}

/// A context of TBS, closed when the last of its users drops it: the
/// transport, or the thread of a command that did not end.
struct Handle {
    handle: *mut c_void,
    api: &'static Api,
}

// SAFETY: a handle of TBS may be used from any thread; TBS orders the
// commands of a context, and `Tbsip_Cancel_Commands` is meant to be called
// from a thread other than the one that waits.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Context for Handle {
    fn submit(&self, command: &[u8]) -> Result<Vec<u8>, Failure> {
        let mut answer = vec![0u8; MAX_RESPONSE];
        let mut size = MAX_RESPONSE as u32;
        // SAFETY: an open context; the command and the buffer live for the
        // call; TBS writes at most `size` bytes and the count to `size`.
        let code = unsafe {
            (self.api.submit)(
                self.handle,
                T::TBS_COMMAND_LOCALITY_ZERO,
                T::TBS_COMMAND_PRIORITY_NORMAL,
                command.as_ptr(),
                command.len() as u32,
                answer.as_mut_ptr(),
                &mut size,
            )
        };
        if code != T::TBS_SUCCESS {
            return Err(failure("Tbsip_Submit_Command", code));
        }
        answer.truncate(response_size(size, "TBS")?);
        Ok(answer)
    }

    fn cancel(&self) {
        // SAFETY: an open context; a cancel with no command that waits does
        // nothing.
        let _ = unsafe { (self.api.cancel)(self.handle) };
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the context of `Tbsi_Context_Create`, closed once.
        let _ = unsafe { (self.api.close)(self.handle) };
    }
}

/// A context of TBS for a TPM 2.0, open as long as the caller holds it,
/// each command within [`Limits::command`] ([`Bounded`]).
pub struct Tbs {
    bounded: Bounded<Handle>,
}

impl Tbs {
    /// Open a context of a TPM 2.0. No `tbs.dll`, no TPM, or a TPM 1.2
    /// alone is the class `Unavailable`.
    pub fn open(limits: Limits) -> Result<Tbs, Failure> {
        let api = api().map_err(Missing::failure)?;
        let params = T::TBS_CONTEXT_PARAMS2 {
            version: T::TBS_CONTEXT_VERSION_TWO,
            Anonymous: T::TBS_CONTEXT_PARAMS2_0 { asUINT32: INCLUDE_TPM20 },
        };
        let mut handle: *mut c_void = core::ptr::null_mut();
        // SAFETY: the parameters of version two live for the call, and TBS
        // reads them through the pointer of version one, as their version
        // says; TBS writes one handle to `handle`.
        let code = unsafe { (api.create)((&raw const params).cast::<T::TBS_CONTEXT_PARAMS>(), &raw mut handle) };
        if code != T::TBS_SUCCESS {
            return Err(failure("Tbsi_Context_Create", code));
        }
        if handle.is_null() {
            return Err(host(Class::Unavailable, "Tbsi_Context_Create of TBS gave no context"));
        }
        Ok(Tbs { bounded: Bounded::new(Handle { handle, api }, limits) })
    }

    /// The TPM that TBS gives: none, a TPM 1.2 alone, or a TPM 2.0. A
    /// Windows with no `tbs.dll` has none.
    pub fn probe() -> Result<Probe, Failure> {
        let api = match api() {
            Ok(api) => api,
            Err(Missing::Library) => return Ok(Probe::NoTpm(Missing::Library.failure().text().to_string())),
            Err(missing) => return Err(missing.failure()),
        };
        let mut info = T::TPM_DEVICE_INFO::default();
        // SAFETY: a TPM_DEVICE_INFO of this function, and its size.
        let code = unsafe { (api.info)(size_of::<T::TPM_DEVICE_INFO>() as u32, (&raw mut info).cast()) };
        probe_of(code, info.tpmVersion)
    }

    /// Whether a command broke the transport ([`Bounded::is_broken`]).
    pub fn is_broken(&self) -> bool {
        self.bounded.is_broken()
    }
}

impl Transport for Tbs {
    fn submit(&mut self, command: &[u8]) -> Result<Vec<u8>, Failure> {
        self.bounded.submit(command)
    }
}
