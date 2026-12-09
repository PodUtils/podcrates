//! Print the facts of this host as rows: `cargo run -p pod-hostprobe --example hostfacts`.

fn main() {
    for r in pod_hostprobe::hostfacts::read().rows() {
        println!("{}\t{}\t{}", r.name, r.value, r.source);
    }
}
