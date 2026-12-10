//! The isolation of a real payload (PodUtils/podvm#828): the network and
//! the IPC namespaces of the namespace rung, the join of them, and the
//! seccomp deny filter with no Landlock. The target has its own `main`
//! (`harness = false`): a child then forks from a process with one thread,
//! and the binary is the payload too (first argument `probe`). As root,
//! the tests run again as uid 65534 (`pod_testkit::nobody`). A host other
//! than Linux has no such namespaces to test.

#[cfg(target_os = "linux")]
#[path = "isolate/linux.rs"]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("skip: the namespaces are Linux only");
}
