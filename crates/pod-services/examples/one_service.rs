//! A binary that names one handle and no lookup by name. Its release build
//! holds the data of that service alone (`strings` shows no other id).
fn main() {
    let service = &pod_services::id::LETSENCRYPT_ACME;
    let url = service.endpoint("directory").map(|e| e.url()).unwrap_or_default();
    println!("{url}");
}
