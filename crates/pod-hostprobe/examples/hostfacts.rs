//! Print the facts of this host as rows: `cargo run -p pod-hostprobe --example hostfacts`.

#[cfg(target_os = "linux")]
fn main() {
    for r in pod_hostprobe::hostfacts::read().rows() {
        println!("{}\t{}\t{}", r.name, r.value, r.source);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("hostfacts reads a Linux host");
}
