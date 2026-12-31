//! The Windows side of [`super::closed`]: the owner and the access
//! list of an opened file, read from its security descriptor; and the files
//! that a crate makes, with an access list of their own that lets in the
//! user, SYSTEM and the Administrators alone, whatever the directory above
//! them lets in, as OpenSSH for Windows makes its files. [`super::dir_win`]
//! makes the directories.

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, Prefix};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_FILE_OBJECT, SE_KERNEL_OBJECT, SE_OBJECT_TYPE,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, GetAce, GetTokenInformation, INHERIT_ONLY_ACE,
    LookupAccountNameW, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFileInformationByHandle,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::closed::{Acl, Entry, UNDER_A_CONDITION, judge, judge_but_for, owned, whose, without_writers};
use super::{Others, Whose};

/// `ACCESS_ALLOWED_ACE_TYPE` and `ACCESS_DENIED_ACE_TYPE`, and the two with a
/// condition (`ACCESS_ALLOWED_CALLBACK_ACE_TYPE` and the denied one).
const ALLOWED: u8 = 0;
const DENIED: u8 = 1;
const ALLOWED_IF: u8 = 9;
const DENIED_IF: u8 = 10;

/// Whether `file` is this user's and closed to others beyond `others`. The
/// refusal ends with the remedy for the file at `path`, where this user has
/// one.
pub(crate) fn closed(path: &Path, file: &File, others: Others) -> Result<(), String> {
    let shown = path.display();
    let (user, acl) = judged(path, file)?;
    judge(&acl, user, others).map_err(|why| match owned(&acl, user) {
        // The reset takes away the entries that are not of the directory.
        true => format!(
            "{shown}: {why}; make it private: icacls \"{shown}\" /reset && icacls \"{shown}\" /inheritance:r /grant:r \
             \"%USERNAME%:F\""
        ),
        false => format!("{shown}: {why}"),
    })
}

/// [`closed`] on Windows, where each of the SIDs `also` may own the file and
/// open it as this user may: the account of a service, or the other user
/// whose file the caller reads. The refusal has no remedy: only the caller
/// knows who else must stay in the list.
pub fn closed_but_for(path: &Path, file: &File, others: Others, also: &[&str]) -> Result<(), String> {
    let (user, acl) = judged(path, file)?;
    judge_but_for(&acl, user, others, also).map_err(|why| format!("{}: {why}", path.display()))
}

/// This user, and the owner and the list of `file`.
fn judged(path: &Path, file: &File) -> Result<(&'static str, Acl), String> {
    let shown = path.display();
    let user = user_sid().map_err(|e| format!("{shown}: this user's SID cannot be read: {e}"))?;
    let acl = acl_of(file)
        .map_err(|e| format!("{shown}: its owner and access list cannot be read: {}", crate::text::io_words(&e)))?;
    Ok((user, acl))
}

/// Whose the open `file` is.
pub(crate) fn file_owner(file: &File) -> io::Result<Whose> {
    Ok(whose(&acl_of(file)?, user_sid().map_err(io::Error::other)?))
}

/// The list of a new file in the place of `file`, for [`create_new_listed`]:
/// what the list of `file` gives, but no right to change it for others.
pub(crate) fn list_without_writers(file: &File) -> io::Result<String> {
    Ok(without_writers(&acl_of(file)?, user_sid().map_err(io::Error::other)?))
}

/// This user's SID, read once, as its string `S-1-5-...`.
pub fn user_sid() -> Result<&'static str, String> {
    static USER: OnceLock<Result<String, String>> = OnceLock::new();
    // SAFETY: the pseudo-handle of this process needs no close.
    USER.get_or_init(|| process_user_sid(unsafe { GetCurrentProcess() }).map_err(|e| crate::text::io_words(&e)))
        .as_deref()
        .map_err(Clone::clone)
}

/// The SID of the user of the process `pid`, as its string: the peer of a
/// named pipe (`GetNamedPipeClientProcessId`).
pub fn sid_of_process(pid: u32) -> io::Result<String> {
    // SAFETY: OpenProcess takes any id; a handle that it gives is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let sid = process_user_sid(process);
    // SAFETY: opened above.
    unsafe { CloseHandle(process) };
    sid
}

fn process_user_sid(process: HANDLE) -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `process` is a handle with the right to query; `token`
    // receives a handle, closed below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut len: u32 = 0;
    // SAFETY: a call with no buffer asks for the length.
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    let size = (buf.len() * 8) as u32;
    // SAFETY: `buf` holds `size` bytes, aligned for a TOKEN_USER.
    let ok = unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut len) };
    let e = io::Error::last_os_error();
    // SAFETY: opened above.
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return Err(e);
    }
    // SAFETY: the buffer holds the TOKEN_USER that was written; its SID
    // points inside the buffer, which lives to the end of this call.
    let sid = unsafe { (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid };
    sid_string(sid)
}

/// The SID of the account `name` (`DOMAIN\NAME`), as its string. The answer
/// can wait on a domain controller.
pub fn sid_of_account(name: &str) -> io::Result<String> {
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // The longest SID, and the longest name of a domain with its NUL.
    let (mut sid, mut domain) = ([0u32; 17], [0u16; 256]);
    let (mut sid_len, mut domain_len, mut kind) = (size_of_val(&sid) as u32, domain.len() as u32, 0);
    // SAFETY: `name` ends with a NUL; each length is the one of its buffer.
    let ok = unsafe {
        LookupAccountNameW(
            std::ptr::null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    sid_string(sid.as_mut_ptr().cast())
}

/// A SID as its string, `S-1-5-...`.
fn sid_string(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: `sid` is a valid SID; `text` receives a string to free.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is a string that ends with a NUL; it is freed once.
    let string = unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let string = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        string
    };
    Ok(string)
}

/// The number of `file` on its volume, as the inode on a Unix system: a file
/// that a rename put at the same name has another one. The time of change
/// alone does not tell two files apart: the clock of Windows can stand for
/// 16 ms.
pub fn file_index(file: &File) -> io::Result<u64> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is the open file's, and `info` lives for the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow))
}

/// The owner and the access list of `file`, opened with the right to read
/// its descriptor (each read open has it).
pub(crate) fn acl_of(file: &File) -> io::Result<Acl> {
    read_security(file, SE_FILE_OBJECT, read_acl)
}

/// The SID of the owner of the named pipe `pipe`, the user that made it: no
/// other user can give a pipe this owner, where the number of the process
/// that made it can be another process's by then.
pub fn owner_of_pipe(pipe: &File) -> io::Result<String> {
    read_security(pipe, SE_KERNEL_OBJECT, |owner, _| sid_string(owner))
}

/// `read` of the owner and the access list of the object of `file`.
fn read_security<T>(
    file: &File,
    kind: SE_OBJECT_TYPE,
    read: impl FnOnce(PSID, *mut ACL) -> io::Result<T>,
) -> io::Result<T> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the handle is the open file's; `owner` and `dacl` point into
    // `descriptor`, which is freed below, after its last use.
    let rc = unsafe {
        GetSecurityInfo(
            file.as_raw_handle() as HANDLE,
            kind,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    let got = read(owner, dacl);
    // SAFETY: allocated by GetSecurityInfo, and no longer used.
    unsafe { LocalFree(descriptor) };
    got
}

fn read_acl(owner: PSID, dacl: *mut ACL) -> io::Result<Acl> {
    let owner = sid_string(owner)?;
    if dacl.is_null() {
        return Ok(Acl { owner, entries: None });
    }
    // SAFETY: a valid list of the descriptor.
    let count = unsafe { (*dacl).AceCount };
    let mut entries = Vec::with_capacity(usize::from(count));
    for index in 0..u32::from(count) {
        let mut ace: *mut c_void = std::ptr::null_mut();
        // SAFETY: `index` is below the count of entries.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: each entry begins with its header.
        let header = unsafe { &*(ace as *const ACE_HEADER) };
        let inherit_only = u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0;
        if ![ALLOWED, DENIED, ALLOWED_IF, DENIED_IF].contains(&header.AceType) {
            // What it gives is not read, so it counts as each right.
            let sid = format!("an entry of the type {}", header.AceType);
            entries.push(Entry { allow: true, inherit_only, sid, mask: u32::MAX });
            continue;
        }
        // SAFETY: an entry of these types is a header, a mask, then the SID,
        // which begins at `SidStart`; a condition follows the SID.
        let (mask, sid) = unsafe {
            let entry = &*(ace as *const ACCESS_ALLOWED_ACE);
            (entry.Mask, std::ptr::addr_of!(entry.SidStart) as PSID)
        };
        let mut sid = sid_string(sid)?;
        if [ALLOWED_IF, DENIED_IF].contains(&header.AceType) {
            sid += UNDER_A_CONDITION;
        }
        entries.push(Entry { allow: [ALLOWED, ALLOWED_IF].contains(&header.AceType), inherit_only, sid, mask });
    }
    Ok(Acl { owner, entries: Some(entries) })
}

/// A security descriptor that LocalFree frees.
pub(super) struct Descriptor(pub(super) PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurity
        // DescriptorW, and freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// The access list of what a crate makes: full control for SYSTEM, the
/// Administrators and the user, and none for anyone else, protected from
/// the entries of the directory above; `inherit` for a directory, whose new
/// files and directories get the same.
pub(super) fn private_descriptor(inherit: bool) -> io::Result<Descriptor> {
    let user = user_sid().map_err(io::Error::other)?;
    let flags = if inherit { "OICI" } else { "" };
    descriptor(&format!("D:P(A;{flags};FA;;;SY)(A;{flags};FA;;;BA)(A;{flags};FA;;;{user})"))
}

/// The security attributes of an object that only SYSTEM, the
/// Administrators and the user may open: the server end of a named pipe. The
/// user owns it, not the group of the administrators, so that a client can
/// tell whose it is ([`owner_of_pipe`]).
pub struct PrivateAttributes {
    attributes: SECURITY_ATTRIBUTES,
    _descriptor: Descriptor,
}

// SAFETY: the descriptor is an allocation that this value owns alone; no
// other thread holds its pointer.
unsafe impl Send for PrivateAttributes {}

impl PrivateAttributes {
    pub fn new() -> io::Result<PrivateAttributes> {
        let user = user_sid().map_err(io::Error::other)?;
        let descriptor = descriptor(&format!("O:{user}D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{user})"))?;
        let attributes = attributes_of(&descriptor);
        Ok(PrivateAttributes { attributes, _descriptor: descriptor })
    }

    /// The pointer for a call that makes the object; valid while `self` lives.
    pub fn as_ptr(&self) -> *const SECURITY_ATTRIBUTES {
        &self.attributes
    }
}

/// The access list of a file that each may read and only those of the
/// private list may change, as OpenSSH for Windows makes a `.pub` file
///: the private list, and reading for Everyone.
fn public_descriptor() -> io::Result<Descriptor> {
    let user = user_sid().map_err(io::Error::other)?;
    descriptor(&format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{user})(A;;FR;;;WD)"))
}

pub(super) fn descriptor(sddl: &str) -> io::Result<Descriptor> {
    let wide: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `wide` ends with a NUL; `descriptor` receives an allocation
    // that `Descriptor` frees.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Descriptor(descriptor))
}

/// The security attributes of a create with `descriptor`, not inherited
/// by a child process; valid while `descriptor` lives.
pub(super) fn attributes_of(descriptor: &Descriptor) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    }
}

/// `path` for a call of Windows, with its NUL. Such a call takes at most 260
/// characters (`MAX_PATH`; 248 for a directory), and more only of an
/// absolute path in the form `\\?\`. The standard library gives that form to
/// each call of its own, so without it a file that it opens cannot be made
/// or replaced here.
pub(super) fn wide(path: &Path) -> io::Result<Vec<u16>> {
    const LONG: usize = 240;
    let plain = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let full = std::path::absolute(path)?;
    if full.as_os_str().encode_wide().count() < LONG {
        return Ok(plain(path));
    }
    let Some(Component::Prefix(prefix)) = full.components().next() else { return Ok(plain(path)) };
    let skip = match prefix.kind() {
        Prefix::Disk(_) => 0,
        // `\\server\share`: `\\?\UNC\server\share`.
        Prefix::UNC(..) => 2,
        _ => return Ok(plain(path)),
    };
    let lead = if skip == 0 { r"\\?\" } else { r"\\?\UNC\" };
    Ok(lead.encode_utf16().chain(full.as_os_str().encode_wide().skip(skip)).chain(Some(0)).collect())
}

/// A new file of this user that nobody else may open, never one that
/// exists, and so never through a link.
pub(crate) fn create_new_private(path: &Path) -> io::Result<File> {
    create_new(path, &private_descriptor(false)?)
}

/// A new file of this user that each may read and nobody else may change,
/// never one that exists.
pub(crate) fn create_new_public(path: &Path) -> io::Result<File> {
    create_new(path, &public_descriptor()?)
}

/// A new file with the access list `list` ([`list_without_writers`]), never
/// one that exists.
pub(crate) fn create_new_listed(path: &Path, list: &str) -> io::Result<File> {
    create_new(path, &descriptor(list)?)
}

/// A new file in the place of `like`: who may read and run `like` may do so
/// with the new one, and only this user, SYSTEM and the Administrators may
/// change it. It takes nothing from the list of its directory, and is never
/// one that exists.
pub fn create_new_like(path: &Path, like: &File) -> io::Result<File> {
    create_new_listed(path, &list_without_writers(like)?)
}

fn create_new(path: &Path, descriptor: &Descriptor) -> io::Result<File> {
    let attributes = attributes_of(descriptor);
    let name = wide(path)?;
    // SAFETY: `name` ends with a NUL, and `attributes` and its descriptor
    // live through the call; the handle that comes back is the file's.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        // A directory at the name gives "Access is denied": it is a name
        // that is there, as on a Unix system.
        return Err(super::temp::as_taken(io::Error::last_os_error(), || super::temp::is_there(path)));
    }
    // SAFETY: a handle that this call opened, owned by the File from now on.
    Ok(unsafe { File::from_raw_handle(handle as _) })
}
