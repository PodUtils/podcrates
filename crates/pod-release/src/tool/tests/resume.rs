//! The resume of a broken download: a stand-in that cuts the body keeps
//! the partial file, and the next call or the next URL sends
//! `Range: bytes=N-`. A `200` or a `416` starts again; a wrong range or
//! wrong bytes end the partial file.

use std::sync::Mutex;

use pod_testkit::stand::Io;

use super::*;

const CUT: usize = 100;

fn asset_bytes() -> Vec<u8> {
    fixture("tool.tar.gz")
}

/// The tool of the archive `tool.tar.gz` from the URLs `urls`.
fn demo(urls: &[String]) -> Tool {
    let bytes = asset_bytes();
    let mut asset = Asset::archive("x86_64", &urls[0], &hex(&sha256(&bytes)), bytes.len() as u64, Pack::TarGz)
        .member("tool", &hex(&sha256(TOOL)))
        .member("sub/helper", &hex(&sha256(HELPER)));
    for mirror in &urls[1..] {
        asset = asset.mirror(mirror);
    }
    Tool::new("demo", "1.0").asset(asset)
}

/// The partial file of `tool` in `store`.
fn part(store: &Path, tool: &Tool) -> PathBuf {
    store.join("demo").join(format!(".{}.part", tool.assets[0].dir_name("1.0")))
}

/// Reads the head of one request, and drops it: the stand-in answers each
/// request the same.
fn skip_head(io: &mut dyn Io) {
    let mut seen = Vec::new();
    let mut chunk = [0u8; 1024];
    while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
        match io.read(&mut chunk) {
            Ok(n) if n > 0 => seen.extend_from_slice(&chunk[..n]),
            _ => return,
        }
    }
}

/// A stand-in that declares the whole asset and cuts its body after
/// [`CUT`] bytes, on each connection.
fn cutting() -> Stand {
    stand::raw(|io| {
        skip_head(io);
        let bytes = asset_bytes();
        let mut out = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len()).into_bytes();
        out.extend_from_slice(&bytes[..CUT]);
        let _ = io.write_all(&out);
    })
    .expect("a stand-in")
}

/// A stand-in that gives each `Range: bytes=N-` as a `206` with the
/// `Content-Range` of `range(N, len)`, and the whole asset to a request
/// with no range; it keeps the first byte of each range (0 for none).
fn ranged(range: fn(usize, usize) -> String) -> (Stand, Arc<Mutex<Vec<usize>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let stand = stand::http(move |req: &Request| {
        let bytes = asset_bytes();
        let from = req.header("range").and_then(|r| r.strip_prefix("bytes=")?.trim_end_matches('-').parse().ok());
        seen.lock().unwrap().push(from.unwrap_or(0));
        match from {
            Some(n) => Answer::new(206, bytes[n..].to_vec()).header("Content-Range", range(n, bytes.len())),
            None => Answer::new(200, bytes),
        }
    })
    .expect("a stand-in");
    (stand, asked)
}

fn right(from: usize, len: usize) -> String {
    format!("bytes {from}-{}/{len}", len - 1)
}

fn at(stand: &Stand) -> String {
    format!("http://127.0.0.1:{}/a/tool.tar.gz", stand.port())
}

#[tokio::test]
async fn a_break_keeps_the_partial_file_and_the_next_call_resumes_it() {
    pod_testkit::need_loopback!();
    let store = tempfile::tempdir().unwrap();
    let cut = cutting();
    let tool = demo(&[at(&cut)]);
    let err = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Unavailable(_)), "{err:?}");
    assert!(err.why().contains(&format!("after {CUT} of 232 bytes")), "{err}");
    assert_eq!(std::fs::read(part(store.path(), &tool)).unwrap(), asset_bytes()[..CUT]);

    // The next call sends a Range from the byte after the partial file.
    let (whole, asked) = ranged(right);
    let tool = demo(&[at(&whole)]);
    let got = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.expect("a resume");
    assert_eq!(got.how, How::Fetched);
    assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL);
    assert_eq!(*asked.lock().unwrap(), [CUT]);
    assert!(!part(store.path(), &tool).exists());
}

#[tokio::test]
async fn the_next_url_resumes_a_break_of_the_first() {
    pod_testkit::need_loopback!();
    let store = tempfile::tempdir().unwrap();
    let cut = cutting();
    let (whole, asked) = ranged(right);
    let tool = demo(&[at(&cut), at(&whole)]);
    let got = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.expect("the mirror");
    assert_eq!(std::fs::read(got.path("sub/helper")).unwrap(), HELPER);
    assert_eq!(*asked.lock().unwrap(), [CUT]);
}

#[tokio::test]
async fn a_200_or_a_416_to_a_range_starts_again() {
    pod_testkit::need_loopback!();
    // A server with no ranges gives the whole asset: the partial file
    // starts again, and its old bytes go.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let whole = stand::http(move |req: &Request| {
        seen.lock().unwrap().push(req.header("range").map(str::to_string));
        Answer::new(200, asset_bytes())
    })
    .unwrap();
    let store = tempfile::tempdir().unwrap();
    let tool = demo(&[at(&whole)]);
    std::fs::create_dir_all(store.path().join("demo")).unwrap();
    std::fs::write(part(store.path(), &tool), b"old bytes of another try").unwrap();
    let got = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.expect("a 200");
    assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL);
    assert_eq!(*asked.lock().unwrap(), [Some("bytes=24-".to_string())]);
    assert!(!part(store.path(), &tool).exists());

    // A 416 to the range: the next request has no range.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let refusing = stand::http(move |req: &Request| {
        seen.lock().unwrap().push(req.header("range").map(str::to_string));
        match req.header("range") {
            Some(_) => Answer::new(416, "").header("Content-Range", "bytes */232"),
            None => Answer::new(200, asset_bytes()),
        }
    })
    .unwrap();
    let store = tempfile::tempdir().unwrap();
    let tool = demo(&[at(&refusing)]);
    std::fs::create_dir_all(store.path().join("demo")).unwrap();
    std::fs::write(part(store.path(), &tool), &asset_bytes()[..CUT]).unwrap();
    fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.expect("a start again");
    assert_eq!(*asked.lock().unwrap(), [Some(format!("bytes={CUT}-")), None]);

    // A partial file of the pinned length or more is no resume.
    let (whole, asked) = ranged(right);
    let store = tempfile::tempdir().unwrap();
    let tool = demo(&[at(&whole)]);
    std::fs::create_dir_all(store.path().join("demo")).unwrap();
    std::fs::write(part(store.path(), &tool), vec![0u8; 232]).unwrap();
    fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.expect("a fetch from 0");
    assert_eq!(*asked.lock().unwrap(), [0]);
}

#[tokio::test]
async fn a_wrong_range_or_wrong_old_bytes_end_the_partial_file() {
    pod_testkit::need_loopback!();
    // The partial file does not hold the first bytes of the asset: the
    // pin refuses the whole, and the partial file goes.
    let (whole, _) = ranged(right);
    let store = tempfile::tempdir().unwrap();
    let tool = demo(&[at(&whole)]);
    std::fs::create_dir_all(store.path().join("demo")).unwrap();
    std::fs::write(part(store.path(), &tool), vec![b'x'; CUT]).unwrap();
    let err = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)) && err.why().contains("the asset has SHA-256 "), "{err:?}");
    nothing_stays(store.path());

    // A 206 from another byte.
    let (shifted, _) = ranged(|from, len| format!("bytes {}-{}/{len}", from - 1, len - 1));
    let tool = demo(&[at(&shifted)]);
    std::fs::write(part(store.path(), &tool), &asset_bytes()[..CUT]).unwrap();
    let err = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    let want = format!("the server answers the range from byte {CUT} with Content-Range \"bytes 99-231/232\"");
    assert!(err.why().contains(&want), "{err}");
    nothing_stays(store.path());

    // A 206 of another total size.
    let (other, _) = ranged(|from, len| format!("bytes {from}-{}/{}", len - 1, len + 1));
    let tool = demo(&[at(&other)]);
    std::fs::write(part(store.path(), &tool), &asset_bytes()[..CUT]).unwrap();
    let err = fetch_arch(&fetcher(), &tool, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)) && err.why().ends_with("not bytes 100-231/232"), "{err:?}");
    nothing_stays(store.path());
}
