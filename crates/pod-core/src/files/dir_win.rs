//! The directories that a crate makes on Windows, each with its access list
//! from its first instant, and the check of one that is there. The check and
//! the change of the list are on one open handle of the directory itself, so
//! that they are of one directory whatever its name leads to by then.

use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::Security::Authorization::{SE_FILE_OBJECT, SetSecurityInfo};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSID,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, READ_CONTROL,
    WRITE_DAC, WRITE_OWNER,
};

use super::closed::{alone, judge, whose};
use super::closed_win::{Descriptor, acl_of, attributes_of, descriptor, private_descriptor, user_sid, wide};
use super::{Others, Whose};

/// A new directory that only the user, SYSTEM and the Administrators may
/// open, and whose new files and directories get the same list; never one
/// that is there. The list comes with the create, so no other user can
/// open the directory before it has its list.
pub(crate) fn create_new_private_dir(path: &Path) -> io::Result<()> {
    create(path, &private_descriptor(true)?)
}

fn create(path: &Path, descriptor: &Descriptor) -> io::Result<()> {
    let attributes = attributes_of(descriptor);
    let name = wide(path)?;
    // SAFETY: `name` ends with a NUL, and `attributes` and its descriptor
    // live through the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `dir` and each missing directory above it, each with the list of
/// [`create_new_private_dir`]: the directories made, the highest first.
pub(crate) fn make_dirs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut made = Vec::new();
    make_missing(dir, &private_descriptor(true)?, &mut made)?;
    Ok(made)
}

/// `dir` made with `descriptor`, once each missing one above it is there.
fn make_missing(dir: &Path, descriptor: &Descriptor, made: &mut Vec<PathBuf>) -> io::Result<()> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    let mut done = create(dir, descriptor);
    if let (Err(e), Some(above)) = (&done, dir.parent())
        && e.kind() == io::ErrorKind::NotFound
    {
        make_missing(above, descriptor, made)?;
        done = create(dir, descriptor);
    }
    match done {
        Ok(()) => made.push(dir.to_path_buf()),
        // It is there, or another process made it first. The root of a drive
        // gives "Access is denied".
        Err(_) if dir.is_dir() => {}
        Err(e) => return Err(e),
    }
    Ok(())
}

/// Whether this call made `dir`, with the list of `descriptor`; the missing
/// directories above it are private ones.
fn made(dir: &Path, descriptor: &Descriptor) -> io::Result<bool> {
    if let Some(above) = dir.parent() {
        make_dirs(above)?;
    }
    let mut made = Vec::new();
    make_missing(dir, descriptor, &mut made)?;
    Ok(!made.is_empty())
}

/// `dir` made, a real directory, and closed to others: when its list lets
/// anyone else in, it gets an access list of its own, which its files
/// inherit. One of another user is refused, also to an administrator, who
/// could change it and lock that user out.
pub(crate) fn make_private_dir(dir: &Path) -> io::Result<()> {
    make_private_with(dir, || ())
}

/// [`make_private_dir`], with `checked` between the check and the change (a
/// test moves the directory there).
fn make_private_with(dir: &Path, checked: impl FnOnce()) -> io::Result<()> {
    let private = private_descriptor(true)?;
    if made(dir, &private)? {
        return Ok(());
    }
    let user = user_sid().map_err(io::Error::other)?;
    let (open, rights) = open_dir(dir, &[WRITE_DAC, 0])?;
    let acl = acl_of(&open)?;
    let Err(why) = judge(&acl, user, Others::NoAccess) else { return Ok(()) };
    if let whose @ (Whose::Theirs(_) | Whose::Unclear(_)) = whose(&acl, user) {
        return Err(whose.refusal(dir));
    }
    if rights == 0 {
        return Err(may_not_change(&why));
    }
    checked();
    set(&open, &private, false)
}

/// `dir` made, or found and not another's, as a directory that this user
/// owns and that lets in this user and SYSTEM alone: not the administrators,
/// who are other users.
pub(crate) fn make_own_dir(dir: &Path) -> io::Result<()> {
    let user = user_sid().map_err(io::Error::other)?;
    let own = descriptor(&format!("O:{user}D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;{user})"))?;
    if made(dir, &own)? {
        return Ok(());
    }
    // To change the owner takes a right that its owner may not have.
    let (open, rights) = open_dir(dir, &[WRITE_DAC | WRITE_OWNER, WRITE_DAC, 0])?;
    let acl = acl_of(&open)?;
    if alone(&acl, user) {
        return Ok(());
    }
    if let whose @ (Whose::Theirs(_) | Whose::Unclear(_)) = whose(&acl, user) {
        return Err(whose.refusal(dir));
    }
    let owns = acl.owner == user;
    if rights & WRITE_DAC == 0 || !owns && rights & WRITE_OWNER == 0 {
        return Err(may_not_change("it is not of this user alone"));
    }
    set(&open, &own, !owns)
}

fn may_not_change(why: &str) -> io::Error {
    let why = format!("{why}, and this user may not change the owner or the access list of the directory");
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

/// Whose `dir` is; a link at its end is followed, as each use of it does.
pub(crate) fn dir_owner(dir: &Path) -> io::Result<Whose> {
    let user = user_sid().map_err(io::Error::other)?;
    let open = std::fs::OpenOptions::new().access_mode(READ_CONTROL).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir);
    Ok(whose(&acl_of(&open?)?, user))
}

/// The directory `dir` itself, never through a link at its end, open to read
/// its owner and its list, with the first of `more` that this user may have;
/// and that one.
fn open_dir(dir: &Path, more: &[u32]) -> io::Result<(File, u32)> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let mut refused = io::Error::from(io::ErrorKind::PermissionDenied);
    for rights in more {
        let access = READ_CONTROL | FILE_READ_ATTRIBUTES | rights;
        match std::fs::OpenOptions::new().access_mode(access).custom_flags(flags).open(dir) {
            Ok(open) => {
                let kind = open.metadata()?.file_type();
                if kind.is_symlink() || !kind.is_dir() {
                    let why = "it is no directory, or a symbolic link";
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
                }
                return Ok((open, *rights));
            }
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => refused = e,
            Err(e) => return Err(e),
        }
    }
    Err(refused)
}

/// Give `dir` the list of `descriptor`, and its owner with `owner_too`.
fn set(dir: &File, descriptor: &Descriptor, owner_too: bool) -> io::Result<()> {
    let (mut present, mut defaulted, mut dacl) = (0, 0, std::ptr::null_mut::<ACL>());
    let mut owner: PSID = std::ptr::null_mut();
    // SAFETY: the descriptor is valid; `dacl` and `owner` point into it, which
    // lives through the next call.
    let read = unsafe {
        GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted) != 0
            && GetSecurityDescriptorOwner(descriptor.0, &mut owner, &mut defaulted) != 0
    };
    if !read {
        return Err(io::Error::last_os_error());
    }
    let owns = if owner_too { OWNER_SECURITY_INFORMATION } else { 0 };
    // SAFETY: the handle is open while it is borrowed; `dacl` and `owner` are
    // the descriptor's.
    let rc = unsafe {
        SetSecurityInfo(
            dir.as_raw_handle() as HANDLE,
            SE_FILE_OBJECT,
            owns | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            owner,
            std::ptr::null_mut(),
            dacl,
            std::ptr::null(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    Ok(())
}

#[cfg(test)]
#[path = "dir_win_tests.rs"]
mod tests;
