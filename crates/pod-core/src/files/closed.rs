//! Whether a file of Windows is closed to the other users of the host
//!: its owner, and whom its access list lets in. The rules are
//! those of OpenSSH for Windows (`check_secure_file_permission` in
//! `contrib/win32/win32compat/w32-sshfileperm.c`): the owner is the user,
//! SYSTEM, the Administrators or TrustedInstaller; an entry that lets
//! another principal change the file refuses it; and for a file that holds
//! a secret, so does an entry that lets another principal read it. A deny
//! entry only takes away, and an entry for the children alone
//! (inherit-only) does not apply to the file, so neither counts. Unlike
//! OpenSSH, the generic rights count too, and no account name is looked up,
//! which can wait on a domain controller: a principal is named by its SID,
//! with the well-known name of a few.
//!
//! [`whose`] says to which user a file or a directory belongs: the user
//! that owns it, never the group of the administrators, which stands for
//! each of them.

use super::{Others, Whose};

/// SYSTEM, the Administrators and TrustedInstaller, which own the host.
const HOST: [&str; 3] = ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];
/// OWNER RIGHTS: the owner of the file, whoever it is. CPython gives it to
/// each directory of mode 0700.
const OWNER_RIGHTS: &str = "S-1-3-4";
/// CREATOR OWNER, in an entry for the children alone: who makes the child.
const CREATOR_OWNER: &str = "S-1-3-0";
/// The right to delete what is in a directory, also what its own list keeps.
const DELETE_CHILD: u32 = 0x40;

/// The rights that change a file: write, append, its extended attributes
/// and attributes, delete, its access list and its owner, and the generic
/// write and all.
pub(crate) const WRITE: u32 = 0x2 | 0x4 | 0x10 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x4000_0000 | 0x1000_0000;
/// The rights that read a file's data: read, its extended attributes, and
/// the generic read and all.
pub(crate) const READ: u32 = 0x1 | 0x8 | 0x8000_0000 | 0x1000_0000;
/// Full control of a file, as `FA` of a list says it, and as the generic one.
const FULL: u32 = 0x1F_01FF;
const GENERIC_ALL: u32 = 0x1000_0000;
/// The rights of a user that may read and run a file.
const READ_AND_RUN: u32 = 0x12_00A9;
/// What an entry that holds under a condition alone has after its SID.
pub(crate) const UNDER_A_CONDITION: &str = " (under a condition)";

/// An entry of an access list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub allow: bool,
    pub inherit_only: bool,
    pub sid: String,
    pub mask: u32,
}

/// The owner and the access list of a file, as SIDs; `entries` is `None`
/// for no list at all, which lets everyone in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Acl {
    pub owner: String,
    pub entries: Option<Vec<Entry>>,
}

/// The principal of an entry, with its condition or none.
fn principal(sid: &str) -> &str {
    sid.strip_suffix(UNDER_A_CONDITION).unwrap_or(sid)
}

/// Whether `sid` is `user`, or owns the host.
fn trusted(sid: &str, user: &str) -> bool {
    sid == user || HOST.contains(&sid)
}

/// Whether `user`, or the host, owns what `acl` is of: then `user` can take
/// away what the list gives to others.
pub(crate) fn owned(acl: &Acl, user: &str) -> bool {
    trusted(&acl.owner, user)
}

/// Why `acl` lets in another principal than `user` beyond `others`.
pub(crate) fn judge(acl: &Acl, user: &str, others: Others) -> Result<(), String> {
    judge_but_for(acl, user, others, &[])
}

/// [`judge`], where each SID of `also` may own the file and do all as `user`
/// may.
pub(crate) fn judge_but_for(acl: &Acl, user: &str, others: Others, also: &[&str]) -> Result<(), String> {
    // The owner is judged first, so its own rights open nothing.
    let trusted =
        |sid: &str| trusted(principal(sid), user) || also.contains(&principal(sid)) || principal(sid) == OWNER_RIGHTS;
    if !trusted(&acl.owner) {
        return Err(format!(
            "it is another user's: its owner is {}, not you, SYSTEM or the Administrators",
            name(&acl.owner)
        ));
    }
    let Some(entries) = &acl.entries else {
        return Err("others can change it: it has no access list, which lets everyone in".into());
    };
    for entry in entries.iter().filter(|e| e.allow && !e.inherit_only && !trusted(&e.sid)) {
        if entry.mask & WRITE != 0 {
            return Err(format!("others can change it: {} may write it", name(&entry.sid)));
        }
        if others == Others::NoAccess && entry.mask & READ != 0 {
            return Err(format!("others can read it: {} may read it", name(&entry.sid)));
        }
    }
    Ok(())
}

/// [`judge`] of a directory that others have no access to. An entry for its
/// children alone counts, as each new file takes it, and so does the right to
/// delete what is in the directory.
pub(crate) fn judge_dir(acl: &Acl, user: &str) -> Result<(), String> {
    let of_dir = |e: &Entry| Entry {
        inherit_only: e.inherit_only && e.sid == CREATOR_OWNER,
        mask: if e.mask & DELETE_CHILD != 0 { e.mask | 0x2 } else { e.mask },
        ..e.clone()
    };
    let entries = acl.entries.as_ref().map(|list| list.iter().map(of_dir).collect());
    judge(&Acl { owner: acl.owner.clone(), entries }, user, Others::NoAccess)
}

/// The commands that close the file `shown` of `user` beyond `others`. Each
/// one runs in `cmd.exe` and in PowerShell, and names `user` by the SID: the
/// name can be of two accounts, and that of SYSTEM is not in `%USERNAME%`. Of
/// a file that others may read, those who can write it keep the right to read
/// and run it, as a program that a service starts.
pub(crate) fn remedy(acl: &Acl, user: &str, others: Others, shown: &str) -> String {
    let writes = |e: &&Entry| e.allow && !e.inherit_only && e.mask & WRITE != 0 && !trusted(&e.sid, user);
    let mut writers: Vec<&str> = acl.entries.iter().flatten().filter(writes).map(|e| &*e.sid).collect();
    writers.sort_unstable();
    writers.dedup();
    if others == Others::Read && !writers.is_empty() && writers.iter().all(|sid| is_sid(sid)) {
        let grants: String = writers.iter().map(|sid| format!(" \"*{sid}:RX\"")).collect();
        return format!(
            "let them read it alone: icacls \"{shown}\" /inheritance:d, then icacls \"{shown}\" /grant:r{grants}"
        );
    }
    format!("make it private: icacls \"{shown}\" /reset, then icacls \"{shown}\" /inheritance:r /grant:r \"*{user}:F\"")
}

/// Whether `text` is a SID alone: an entry with a condition or of a type that
/// is not read has more.
fn is_sid(text: &str) -> bool {
    text.strip_prefix("S-1-").is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

/// Whose `acl` is, more strictly than [`judge`]: what an administrator makes
/// is owned by the group Administrators, so that owner says nothing of the
/// user. There the one account that the list lets write does; two of them, or
/// an account that may be a group, are no sign of this user.
pub(crate) fn whose(acl: &Acl, user: &str) -> Whose {
    if acl.owner == user {
        return Whose::Ours;
    }
    if !HOST.contains(&&*acl.owner) {
        return Whose::Theirs(acl.owner.clone());
    }
    let writes = |e: &&Entry| e.allow && !e.inherit_only && e.mask & WRITE != 0;
    let writers: Vec<&str> = acl.entries.iter().flatten().filter(writes).map(|e| principal(&e.sid)).collect();
    match writers.iter().find(|sid| !trusted(sid, user) && account(sid)) {
        Some(other) => Whose::Unclear(other.to_string()),
        None if writers.contains(&user) => Whose::Ours,
        None => Whose::Nobody,
    }
}

/// Whether the owner is `user`, and the list gives it all, and nothing to
/// anybody else but SYSTEM.
pub(crate) fn alone(acl: &Acl, user: &str) -> bool {
    let known = |e: &Entry| !e.allow || e.sid == user || e.sid == HOST[0];
    let all =
        |e: &Entry| e.allow && !e.inherit_only && e.sid == user && (e.mask & FULL == FULL || e.mask & GENERIC_ALL != 0);
    let entries = acl.entries.as_deref().unwrap_or_default();
    acl.owner == user && entries.iter().any(all) && entries.iter().all(known)
}

/// Whether a SID can be a user's: one of this host or a domain, or of Entra,
/// or the account of a service (LocalService, NetworkService, `NT SERVICE\NAME`
/// but not the group of them all, and a pool of IIS). Below 1000 are the
/// groups that each host has, and a few users that nobody logs in as; 500 is
/// the Administrator.
fn account(sid: &str) -> bool {
    let number = || sid.rsplit('-').next().and_then(|n| n.parse::<u32>().ok());
    ["S-1-5-19", "S-1-5-20"].contains(&sid)
        || sid.starts_with("S-1-5-80-") && sid != "S-1-5-80-0"
        || sid.starts_with("S-1-5-82-")
        || sid.starts_with("S-1-12-1-")
        || sid.starts_with("S-1-5-21-") && number().is_some_and(|number| number == 500 || number >= 1000)
}

/// The list of a new file of `user` in the place of the one of `acl`, in the
/// words of a security descriptor: what `acl` gives, but no right to change
/// the file for anybody but `user` and the host. It takes nothing from the
/// directory.
pub(crate) fn without_writers(acl: &Acl, user: &str) -> String {
    let everyone = Entry { allow: true, inherit_only: false, sid: "S-1-1-0".into(), mask: READ_AND_RUN };
    let no_list = [HOST[0], HOST[1]].map(|sid| Entry { sid: sid.into(), mask: FULL, ..everyone.clone() });
    let no_list = [&no_list[..], &[everyone]].concat();
    // A name that is no SID is an entry with a condition or of a type that is
    // not known: it gives nothing here.
    let plain = |e: &&Entry| !e.inherit_only && e.sid != user && is_sid(&e.sid);
    let entries: Vec<&Entry> = acl.entries.as_ref().unwrap_or(&no_list).iter().filter(plain).collect();
    let mut list = String::from("D:P");
    // The entries that take away come first, as Windows orders a list.
    for entry in entries.iter().filter(|e| !e.allow) {
        list += &format!("(D;;0x{:x};;;{})", entry.mask, entry.sid);
    }
    list += &format!("(A;;FA;;;{user})");
    for entry in entries.iter().filter(|e| e.allow) {
        let mask = if HOST.contains(&&*entry.sid) { entry.mask } else { read_only(entry.mask) };
        if mask != 0 {
            list += &format!("(A;;0x{mask:x};;;{})", entry.sid);
        }
    }
    list
}

/// `mask` with no right that changes a file, and with no generic right: the
/// rights of a file that a generic one stands for are in its place.
fn read_only(mask: u32) -> u32 {
    const GENERIC: [(u32, u32); 3] = [(0x8000_0000, 0x12_0089), (0x2000_0000, 0x12_00A0), (GENERIC_ALL, READ_AND_RUN)];
    let named = GENERIC.iter().filter(|(generic, _)| mask & generic != 0).fold(mask, |mask, (_, rights)| mask | rights);
    named & 0x00FF_FFFF & !WRITE
}

/// A SID, with its well-known name when it has one.
fn name(sid: &str) -> String {
    let known = match sid {
        "S-1-1-0" => "Everyone",
        "S-1-5-11" => "Authenticated Users",
        "S-1-5-32-545" => "the group Users",
        "S-1-5-32-546" => "the group Guests",
        "S-1-5-4" => "Interactive",
        "S-1-5-7" => "Anonymous",
        _ => return sid.to_string(),
    };
    format!("{known} ({sid})")
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "S-1-5-21-1-2-3-1001";

    fn entry(sid: &str, mask: u32) -> Entry {
        Entry { allow: true, inherit_only: false, sid: sid.into(), mask }
    }

    /// The list of a file of the user's profile: the user, SYSTEM and the
    /// Administrators, each with full control.
    fn profile() -> Vec<Entry> {
        vec![entry(USER, 0x1F_01FF), entry("S-1-5-18", 0x1F_01FF), entry("S-1-5-32-544", 0x1F_01FF)]
    }

    #[test]
    fn closed_accepts_a_file_of_the_profile_owned_by_the_user_or_the_host() {
        for owner in [USER, "S-1-5-18", "S-1-5-32-544"] {
            let acl = Acl { owner: owner.into(), entries: Some(profile()) };
            assert_eq!(judge(&acl, USER, Others::NoAccess), Ok(()), "{owner}");
        }
    }

    #[test]
    fn closed_refuses_another_owner_and_no_list() {
        let theirs = Acl { owner: "S-1-5-21-1-2-3-1002".into(), entries: Some(profile()) };
        assert!(judge(&theirs, USER, Others::Read).unwrap_err().contains("another user's"));
        assert!(!owned(&theirs, USER), "no remedy of this user changes its list");
        let open = Acl { owner: USER.into(), entries: None };
        assert!(owned(&open, USER));
        assert!(judge(&open, USER, Others::Read).unwrap_err().contains("no access list"));
    }

    #[test]
    fn closed_refuses_a_writer_and_for_a_secret_a_reader() {
        // Write, append, the access list, the generic write, full control.
        for mask in [0x2, 0x4, 0x4_0000, 0x4000_0000, 0x1F_01FF] {
            let mut list = profile();
            list.push(entry("S-1-5-32-545", mask));
            let acl = Acl { owner: USER.into(), entries: Some(list) };
            let why = judge(&acl, USER, Others::Read).unwrap_err();
            assert!(why.contains("others can change it") && why.contains("the group Users"), "{mask:#x}: {why}");
        }
        let mut list = profile();
        list.push(entry("S-1-1-0", 0x12_0089));
        let acl = Acl { owner: USER.into(), entries: Some(list) };
        assert_eq!(judge(&acl, USER, Others::Read), Ok(()), "a reader of a file that holds no secret");
        assert!(judge(&acl, USER, Others::NoAccess).unwrap_err().contains("others can read it: Everyone"));
    }

    /// The rights of the owner open nothing beyond the owner.
    #[test]
    fn the_rights_of_the_owner_do_not_open_a_file() {
        let of = |owner: &str| {
            let entries = Some(vec![entry("S-1-5-18", 0x1F_01FF), entry(OWNER_RIGHTS, 0x1F_01FF)]);
            judge(&Acl { owner: owner.into(), entries }, USER, Others::NoAccess)
        };
        assert_eq!(of(USER), Ok(()));
        assert!(of("S-1-5-21-1-2-3-1002").unwrap_err().contains("another user's"));
    }

    /// What the new files of a directory take opens the directory.
    #[test]
    fn judge_dir_counts_what_the_children_take() {
        let of = |more: Entry| {
            let entries = Some([profile(), vec![more]].concat());
            judge_dir(&Acl { owner: USER.into(), entries }, USER)
        };
        let children = |sid: &str| Entry { inherit_only: true, ..entry(sid, 0x12_0089) };
        assert!(of(children("S-1-5-32-545")).unwrap_err().contains("others can read it: the group Users"));
        assert_eq!(of(children(CREATOR_OWNER)), Ok(()), "who may make a file there is of this user or the host");
        assert!(of(entry("S-1-5-32-545", DELETE_CHILD)).unwrap_err().contains("others can change it: the group Users"));
        assert_eq!(of(Entry { allow: false, ..entry("S-1-1-0", 0x1F_01FF) }), Ok(()));
    }

    /// The words name this user by the SID, and who can only read or run a
    /// file that others may read keeps that right.
    #[test]
    fn the_remedy_names_the_user_by_the_sid() {
        let of =
            |entries: Option<Vec<Entry>>, others| remedy(&Acl { owner: USER.into(), entries }, USER, others, "C:\\a b");
        let private = format!(
            "make it private: icacls \"C:\\a b\" /reset, then icacls \"C:\\a b\" /inheritance:r /grant:r \"*{USER}:F\""
        );
        let list = [profile(), vec![entry("S-1-5-32-545", 0x13_01BF), entry("S-1-1-0", 0x12_00A9)]].concat();
        assert_eq!(of(Some(list.clone()), Others::NoAccess), private);
        assert_eq!(
            of(Some(list), Others::Read),
            "let them read it alone: icacls \"C:\\a b\" /inheritance:d, then icacls \"C:\\a b\" /grant:r \"*S-1-5-32-545:RX\""
        );
        assert_eq!(of(None, Others::Read), private, "no list names nobody");
        let condition = entry(&format!("S-1-1-0{UNDER_A_CONDITION}"), 0x2);
        assert_eq!(of(Some(vec![condition]), Others::Read), private);
    }

    /// Two administrators of one host: what each makes is owned by their
    /// group, and still it is the one's or the other's.
    #[test]
    fn a_directory_of_the_administrators_is_the_users_that_its_list_names() {
        const OTHER: &str = "S-1-5-21-1-2-3-500";
        const GROUP: &str = "S-1-5-32-544";
        let unclear = || Whose::Unclear(OTHER.into());
        for (owner, writers, want) in [
            (USER, &[OTHER][..], Whose::Ours),
            (OTHER, &[USER], Whose::Theirs(OTHER.into())),
            (GROUP, &["S-1-5-18", GROUP, USER], Whose::Ours),
            (GROUP, &["S-1-5-18", GROUP, OTHER], unclear()),
            // Named beside this user: neither is the one.
            (GROUP, &[USER, OTHER], unclear()),
            ("S-1-5-18", &[OTHER], unclear()),
            // Domain Users, Users and Everyone are nobody.
            (GROUP, &["S-1-5-21-1-2-3-513", "S-1-5-32-545", "S-1-1-0"], Whose::Nobody),
            (GROUP, &["S-1-12-1-7-8-9-10"], Whose::Unclear("S-1-12-1-7-8-9-10".into())),
            // The account of a service is another user, the group of all
            // services and TrustedInstaller are not.
            (GROUP, &["S-1-5-19"], Whose::Unclear("S-1-5-19".into())),
            (GROUP, &[USER, "S-1-5-80-1-2-3-4-5"], Whose::Unclear("S-1-5-80-1-2-3-4-5".into())),
            (GROUP, &[USER, "S-1-5-80-0", HOST[2]], Whose::Ours),
        ] {
            let entries = writers.iter().map(|sid| entry(sid, 0x1F_01FF)).collect();
            assert_eq!(whose(&Acl { owner: owner.into(), entries: Some(entries) }, USER), want, "{owner} {writers:?}");
        }
        let of = |entry: Entry| whose(&Acl { owner: GROUP.into(), entries: Some(vec![entry]) }, USER);
        assert_eq!(of(entry(USER, 0x12_0089)), Whose::Nobody, "who may only read is not its user");
        let children = Entry { inherit_only: true, ..entry(USER, 0x1F_01FF) };
        assert_eq!(of(children), Whose::Nobody, "what is for the children alone is not for the directory");
    }

    #[test]
    fn alone_lets_in_the_user_and_the_system() {
        let is = |owner: &str, sids: &[&str]| {
            let entries = Some(sids.iter().map(|sid| entry(sid, 0x1F_01FF)).collect());
            alone(&Acl { owner: owner.into(), entries }, USER)
        };
        assert!(is(USER, &["S-1-5-18", USER]));
        assert!(!is("S-1-5-32-544", &["S-1-5-18", USER]), "the owner may change the list");
        assert!(!is(USER, &["S-1-5-18", USER, "S-1-5-32-544"]));
        assert!(!is(USER, &["S-1-5-18"]) && !alone(&Acl { owner: USER.into(), entries: None }, USER));
        for less in [entry(USER, 0x12_0089), Entry { inherit_only: true, ..entry(USER, 0x1F_01FF) }] {
            assert!(!alone(&Acl { owner: USER.into(), entries: Some(vec![less]) }, USER), "it cannot use it");
        }
    }

    /// An entry with a condition can let its principal in, so it counts as
    /// one with none; one that is not read counts as each right.
    #[test]
    fn an_entry_with_a_condition_or_of_an_unknown_type_opens_the_file() {
        let judged = |sid: String| {
            let acl = Acl { owner: USER.into(), entries: Some(vec![entry(&sid, 0x1F_01FF)]) };
            judge(&acl, USER, Others::Read)
        };
        assert!(judged(format!("S-1-1-0{UNDER_A_CONDITION}")).unwrap_err().contains("(under a condition) may write"));
        assert_eq!(judged(format!("{USER}{UNDER_A_CONDITION}")), Ok(()), "this user may do it with none");
        assert!(judged("an entry of the type 5".into()).unwrap_err().contains("an entry of the type 5 may write"));
    }

    /// Another user that the caller names may own the file and be in its
    /// list, and still nobody else may.
    #[test]
    fn judge_but_for_one_user_lets_in_that_one_alone() {
        const OTHER: &str = "S-1-5-21-1-2-3-1002";
        let mut acl = Acl { owner: OTHER.into(), entries: Some(vec![entry(OTHER, 0x1F_01FF), entry(USER, 0x1)]) };
        assert!(judge(&acl, USER, Others::NoAccess).is_err());
        assert_eq!(judge_but_for(&acl, USER, Others::NoAccess, &[OTHER]), Ok(()));
        acl.entries.as_mut().unwrap().push(entry("S-1-5-32-545", 0x1));
        assert!(judge_but_for(&acl, USER, Others::NoAccess, &[OTHER]).unwrap_err().contains("the group Users"));
    }

    /// Who could read and run the old file can do so with the new one, who
    /// could change it cannot, and an entry with a condition gives nothing.
    #[test]
    fn without_writers_keeps_the_readers_alone() {
        let list = |entries: Option<Vec<Entry>>| without_writers(&Acl { owner: USER.into(), entries }, USER);
        let users = "S-1-5-32-545";
        assert_eq!(list(Some(vec![entry(users, 0x13_01BF)])), format!("D:P(A;;FA;;;{USER})(A;;0x1200a9;;;{users})"));
        assert_eq!(list(Some(vec![entry(users, 0x1000_0000)])), format!("D:P(A;;FA;;;{USER})(A;;0x1200a9;;;{users})"));
        assert_eq!(list(Some(vec![entry(users, 0x4000_0002)])), format!("D:P(A;;FA;;;{USER})"), "a writer alone");
        let gone = [
            entry(USER, 0x1),
            entry(&format!("{users}{UNDER_A_CONDITION}"), 0x1),
            Entry { inherit_only: true, ..entry(users, 0x1) },
        ];
        assert_eq!(list(Some(gone.to_vec())), format!("D:P(A;;FA;;;{USER})"));
        let taken = Entry { allow: false, ..entry(users, 0x1) };
        let host = entry("S-1-5-18", 0x1F_01FF);
        assert_eq!(
            list(Some(vec![host, taken])),
            format!("D:P(D;;0x1;;;{users})(A;;FA;;;{USER})(A;;0x1f01ff;;;S-1-5-18)")
        );
        assert!(list(None).ends_with("(A;;0x1200a9;;;S-1-1-0)"), "no list lets everyone in");
    }

    /// A deny entry, an entry for the children alone, and an entry that
    /// reads only attributes let nobody change or read the file.
    #[test]
    fn closed_ignores_what_does_not_open_the_file() {
        let mut list = profile();
        list.push(Entry { allow: false, inherit_only: false, sid: "S-1-1-0".into(), mask: 0x1F_01FF });
        list.push(Entry { allow: true, inherit_only: true, sid: "S-1-5-32-545".into(), mask: 0x1F_01FF });
        list.push(entry("S-1-5-11", 0x80));
        let acl = Acl { owner: USER.into(), entries: Some(list) };
        assert_eq!(judge(&acl, USER, Others::NoAccess), Ok(()));
    }
}
