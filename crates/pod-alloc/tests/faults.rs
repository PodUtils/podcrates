//! What the allocator does at a fault of memory: the test starts itself for
//! each case, and the case must end by a signal.
#![cfg(target_os = "linux")]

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
    if pod_alloc::NAME == "system" {
        return;
    }
    if let Ok(case) = std::env::var(CASE) {
        fault(&case);
        return;
    }
    // mimalloc does not find the second free of a large block on 32 bits.
    let large = cfg!(target_pointer_width = "64").then_some("double 65536");
    for case in ["double 24", "past 24", "foreign 24"].into_iter().chain(large) {
        let mut child = Command::new(std::env::current_exe().unwrap());
        let child = child.args(["a_fault_of_memory_ends_the_process", "--exact"]).env(CASE, case).output().unwrap();
        assert!(child.status.signal().is_some(), "{case}: the process went on: {child:?}");
    }
}
