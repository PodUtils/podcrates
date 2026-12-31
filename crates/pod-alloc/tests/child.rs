//! The allocator changes nothing that a child process inherits, and it has
//! no huge page in its own memory.
#![cfg(target_os = "linux")]

use std::process::Command;

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

/// The features of this build are the ones that ship, or the plain mimalloc.
#[test]
fn the_allocator_says_what_it_is() {
    let plain = pod_alloc::SHIPS.is_some() && !cfg!(feature = "secure");
    assert_eq!(pod_alloc::secure_level(), if plain { Some(0) } else { pod_alloc::SHIPS });
}

fn thp_line(status: &str) -> Option<String> {
    status.lines().find(|line| line.starts_with("THP_enabled:")).map(str::to_owned)
}

#[test]
fn a_child_keeps_its_huge_pages() {
    let work: Vec<Vec<u8>> = (0..64).map(|_| vec![1u8; 256 * 1024]).collect();
    drop(work);
    pod_alloc::idle();
    // A kernel before 5.0 has no such line.
    let Some(own) = thp_line(&std::fs::read_to_string("/proc/self/status").unwrap()) else { return };
    let child = Command::new("cat").arg("/proc/self/status").output().unwrap();
    let child = thp_line(&String::from_utf8(child.stdout).unwrap()).unwrap();
    assert_eq!(own.split_whitespace().last(), Some("1"), "the switch of this process");
    assert_eq!(child.split_whitespace().last(), Some("1"), "the switch of the child");
}

/// The variables of mimalloc that its secure mode reads too: with them, the
/// program writes no line and its child keeps its huge pages.
#[test]
#[cfg(target_env = "musl")]
fn a_variable_of_the_user_changes_nothing() {
    let mut again = Command::new(std::env::current_exe().unwrap());
    again.args(["a_child_keeps_its_huge_pages", "--exact"]);
    for name in ["ALLOW_THP", "VERBOSE", "SHOW_STATS", "SHOW_ERRORS"] {
        again.env(format!("MIMALLOC_{name}"), if name == "ALLOW_THP" { "0" } else { "1" });
    }
    let profile = std::env::temp_dir().join(format!("pod-alloc-profile-{}", std::process::id()));
    again.env("MIMALLOC_PROFILE", &profile);
    let done = again.output().unwrap();
    assert!(!profile.exists(), "a profile of the memory of the program");
    assert!(done.status.success(), "{done:?}");
    assert_eq!(String::from_utf8_lossy(&done.stderr), "", "a line of the allocator");
}

/// The mapping that holds a block has the flag `nh`: no huge page.
#[test]
#[cfg(target_env = "musl")]
fn the_memory_of_the_allocator_has_no_huge_page() {
    if pod_alloc::NAME == "system" || !std::path::Path::new("/sys/kernel/mm/transparent_hugepage").exists() {
        return;
    }
    // qemu-user drops the advice of the allocator, so no flag comes.
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user gives the kernel no advice of the program");
        return;
    }
    let block = vec![1u8; 256 * 1024];
    let at = block.as_ptr() as usize;
    let maps = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let mut inside = false;
    for line in maps.lines() {
        let range = line.split_whitespace().next().and_then(|r| r.split_once('-'));
        let ends =
            range.and_then(|(a, b)| Some((usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?)));
        if let Some((from, to)) = ends {
            inside = (from..to).contains(&at);
        } else if inside && line.starts_with("VmFlags:") {
            assert!(line.split_whitespace().any(|flag| flag == "nh"), "{line}");
            return;
        }
    }
    panic!("no mapping holds the block");
}
