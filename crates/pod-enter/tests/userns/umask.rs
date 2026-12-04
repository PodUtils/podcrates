//! The file mode mask of the payload (`Plan::umask`, PodUtils/podvm#742):
//! the payload gets the mask of the plan (docker gives 0o022), or the mask
//! of the caller with none. The child sets it after the setup of the tree:
//! the working directory that the child makes under the tmpfs of the rung
//! keeps the mode that the mask of the caller gives (`mkdir` with 0o755).
//! As root, the chroot rung gives the mask too.

use super::*;

/// The mask of this process (`Umask:` of `/proc/self/status`, Linux 4.7).
fn mask_of_the_caller() -> u32 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let word = status.lines().find_map(|l| l.strip_prefix("Umask:")).expect("a line Umask:");
    u32::from_str_radix(word.trim(), 8).unwrap()
}

/// The `ls -l` word of a directory that `mkdir` makes with 0o755 under the
/// mask `mask`.
fn made_with(mask: u32) -> String {
    let mode = 0o755 & !mask;
    let bits = "rwxrwxrwx".chars().enumerate();
    let word: String = bits.map(|(i, c)| if mode & (1 << (8 - i)) != 0 { c } else { '-' }).collect();
    format!("d{word}")
}

pub fn of_the_plan(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let caller = mask_of_the_caller();
    let made = made_with(caller);
    for (mask, want) in [(Some(0o022), 0o022), (Some(0o077), 0o077), (None, caller)] {
        let script = format!("test \"$(umask)\" = {want:04o} || exit 3; ls -ld /tmp/wd | grep -q '^{made} ' || exit 4");
        let mut p = plan(&script, None);
        p.working_dir = "/tmp/wd/deep".to_string();
        p.umask = mask;
        let mut err = Vec::new();
        let code = run_namespace(&dir, &p, &mut err);
        let err = String::from_utf8_lossy(&err);
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the mask {mask:?} (the caller: {caller:04o}): {err}");
        assert!(!err.contains("entered chroot instead"), "{err}");
    }
    if nobody::is_root() {
        let mut p = plan("test \"$(umask)\" = 0077 || exit 3", None);
        p.umask = Some(0o077);
        let mut err = Vec::new();
        let code = pod_enter::spawn(&dir, &p, &mut err).and_then(|c| c.wait());
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the chroot rung: {}", String::from_utf8_lossy(&err));
    }
}
