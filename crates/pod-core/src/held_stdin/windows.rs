use super::{Capability, Movement, changed};
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
    System::{
        Console::{GetStdHandle, STD_INPUT_HANDLE},
        Pipes::{GetNamedPipeInfo, PIPE_TYPE_MESSAGE, PeekNamedPipe},
    },
};

pub(super) fn stdin() -> io::Result<File> {
    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::new(io::ErrorKind::NotFound, "stdin is closed"));
    }
    let owned = unsafe { BorrowedHandle::borrow_raw(handle) }.try_clone_to_owned()?;
    Ok(File::from(owned))
}

pub(super) struct Look;

pub(super) fn classify(file: &File, _limit: usize) -> io::Result<(Capability, Option<Look>)> {
    let handle = file.as_raw_handle();
    match unsafe { GetFileType(handle) } {
        FILE_TYPE_DISK => Ok((Capability::SeekBack, None)),
        FILE_TYPE_PIPE => {
            let mut flags = 0;
            if unsafe { GetNamedPipeInfo(handle, &mut flags, null_mut(), null_mut(), null_mut()) } != 0
                && flags & PIPE_TYPE_MESSAGE == 0
                && Look.peek(file, &mut [0]).is_ok()
            {
                return Ok((Capability::Pipe, Some(Look)));
            }
            Ok((Capability::WaitForYes, None))
        }
        _ => Ok((Capability::WaitForYes, None)),
    }
}

impl Look {
    pub(super) fn peek(&self, file: &File, buf: &mut [u8]) -> io::Result<(usize, bool)> {
        let mut n = 0;
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        if unsafe { PeekNamedPipe(file.as_raw_handle(), buf.as_mut_ptr().cast(), len, &mut n, null_mut(), null_mut()) }
            != 0
        {
            return Ok((n as usize, false));
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) { Ok((0, true)) } else { Err(err) }
    }

    pub(super) fn commit(&self, file: &File, prefix: &[u8], movement: &mut Movement) -> io::Result<()> {
        let mut copy = vec![0; prefix.len()];
        if self.peek(file, &mut copy)?.0 != prefix.len() || copy != prefix {
            return Err(changed());
        }
        let mut at = 0;
        while at < prefix.len() {
            let n = read_pipe(file, &mut copy[at..])?;
            movement.taken |= n != 0;
            if n == 0 || copy[at..at + n] != prefix[at..at + n] {
                return Err(changed());
            }
            at += n;
        }
        Ok(())
    }
}

use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::{
    Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_NOT_FOUND},
    Storage::FileSystem::{FILE_TYPE_CHAR, ReadFile},
    System::{
        IO::{CancelIoEx, CancelSynchronousIo, GetOverlappedResult, OVERLAPPED},
        Threading::{CreateEventW, GetCurrentProcess, GetCurrentThread},
    },
};

fn read_pipe(file: &File, bytes: &mut [u8]) -> io::Result<usize> {
    let handle = file.as_raw_handle();
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    // The low bit keeps this private completion off a caller's completion port.
    let mut request = OVERLAPPED { hEvent: event.as_raw_handle().map_addr(|addr| addr | 1), ..Default::default() };
    let mut n = 0;
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    if unsafe { ReadFile(handle, bytes.as_mut_ptr(), len, &mut n, &mut request) } != 0 {
        return Ok(n as usize);
    }
    let mut err = io::Error::last_os_error();
    if err.raw_os_error() == Some(ERROR_IO_PENDING as i32) {
        // Keep both the buffer and request alive until the operation ends.
        if unsafe { GetOverlappedResult(handle, &request, &mut n, 1) } != 0 {
            return Ok(n as usize);
        }
        err = io::Error::last_os_error();
    }
    match err.raw_os_error() {
        Some(code) if code == ERROR_BROKEN_PIPE as i32 => Ok(0),
        // The rest of a long message stays for the next read. `ReadFile` can leave
        // its own count at 0 then, and the request has it.
        Some(code) if code == ERROR_MORE_DATA as i32 && (n > 0 || request.InternalHigh > 0) => {
            Ok(request.InternalHigh.max(n as usize))
        }
        _ => Err(err),
    }
}

/// Keep the pool thread here only while this read can be cancelled.
#[derive(Default)]
pub(super) struct Active(Mutex<Option<(OwnedHandle, Arc<File>)>>);

impl Active {
    pub(super) fn read(&self, file: Arc<File>, buf: &mut [u8]) -> io::Result<usize> {
        let process = unsafe { GetCurrentProcess() };
        let mut thread = null_mut();
        if unsafe { DuplicateHandle(process, GetCurrentThread(), process, &mut thread, 0, 0, DUPLICATE_SAME_ACCESS) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
        let handle = file.as_raw_handle();
        let kind = unsafe { GetFileType(handle) };
        *self.0.lock().unwrap() = Some((thread, file.clone()));
        let result = if kind == FILE_TYPE_PIPE {
            read_pipe(&file, buf)
        } else if kind == FILE_TYPE_CHAR {
            // ReadFile handles console input in the console's input code page.
            let mut n = 0;
            if unsafe { ReadFile(handle, buf.as_mut_ptr(), buf.len() as u32, &mut n, null_mut()) } == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        } else {
            file.as_ref().read(buf)
        };
        self.0.lock().unwrap().take();
        result
    }

    pub(super) fn cancel(&self) -> bool {
        let active = self.0.lock().unwrap();
        let Some((thread, file)) = active.as_ref() else {
            return false;
        };
        // Both kinds of handle are legal. Only this read uses the duplicate.
        // Hold the lock so the pool cannot reuse the thread during cancellation.
        if unsafe { CancelSynchronousIo(thread.as_raw_handle()) } != 0 {
            return true;
        }
        if unsafe { CancelIoEx(file.as_raw_handle(), std::ptr::null()) } != 0 {
            return true;
        }
        // NOT_FOUND can mean that the thread is just about to issue its read.
        io::Error::last_os_error().raw_os_error() != Some(ERROR_NOT_FOUND as i32)
    }
}
