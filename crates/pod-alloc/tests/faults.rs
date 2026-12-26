//! What the allocator does at a fault of memory: the test starts itself for
//! each case, and the case must end by a signal.
#![cfg(all(
    target_os = "linux",
    target_env = "musl",
    feature = "secure",
    not(feature = "jemalloc"),
    not(feature = "system")
))]

use std::alloc::{GlobalAlloc, Layout};
use std::hint::black_box;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

const CASE: &str = "POD_ALLOC_FAULT";

fn fault(case: &str) {
    let (name, size) = case.split_once(' ').unwrap();
    let size: usize = size.parse().unwrap();
    let layout = Layout::from_size_align(size, 8).unwrap();
    // SAFETY: none, that is the test: the process must end.
    unsafe {
        let block = black_box(ALLOC.alloc(layout));
        match name {
            "double" => {
                ALLOC.dealloc(block, layout);
                ALLOC.dealloc(black_box(block), layout);
            }
            "past" => {
                black_box(block.add(size)).write_bytes(0xaa, 8);
                ALLOC.dealloc(block, layout);
            }
            _ => {
                let mut other = [0u64; 32];
                ALLOC.dealloc(black_box(other.as_mut_ptr().add(8).cast()), layout);
            }
        }
    }
}

#[test]
fn a_fault_of_memory_ends_the_process() {
    if let Ok(case) = std::env::var(CASE) {
        fault(&case);
        return;
    }
    for case in ["double 24", "double 65536", "past 24", "foreign 24"] {
        let mut child = Command::new(std::env::current_exe().unwrap());
        let child = child.args(["a_fault_of_memory_ends_the_process", "--exact"]).env(CASE, case).output().unwrap();
        assert!(child.status.signal().is_some(), "{case}: the process went on: {child:?}");
    }
}
