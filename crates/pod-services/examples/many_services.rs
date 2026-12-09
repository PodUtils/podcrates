//! The same output through `get`: the binary holds each service.
fn main() {
    let service = pod_services::get(&std::env::args().nth(1).unwrap_or_default());
    let url = service.and_then(|s| s.endpoint("directory")).map(|e| e.url()).unwrap_or_default();
    println!("{url}");
}
