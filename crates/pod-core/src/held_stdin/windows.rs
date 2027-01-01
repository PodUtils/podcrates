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

    pub(super) fn commit(&self, mut file: &File, prefix: &[u8], movement: &mut Movement) -> io::Result<()> {
        let mut copy = vec![0; prefix.len()];
        if self.peek(file, &mut copy)?.0 != prefix.len() || copy != prefix {
            return Err(changed());
        }
        let mut at = 0;
        while at < prefix.len() {
            let n = file.read(&mut copy[at..])?;
            movement.taken |= n != 0;
            if n == 0 || copy[at..at + n] != prefix[at..at + n] {
                return Err(changed());
            }
            at += n;
        }
        Ok(())
    }
}
