//! A source of the caller before the URLs: pinned bytes land with no
//! request, other bytes end the fetch with no request, and a source with
//! no bytes or a failed source hands over to the URLs.

use super::*;

/// A source that writes `bytes` into its file and counts its calls.
fn giving(bytes: Option<Vec<u8>>, calls: &AtomicUsize) -> impl Fn(&Asset, &Path) -> Result<bool, String> + Sync + '_ {
    move |_: &Asset, into: &Path| {
        calls.fetch_add(1, Ordering::SeqCst);
        assert!(std::fs::symlink_metadata(into).is_err(), "the file of the source is new");
        match &bytes {
            Some(bytes) => std::fs::write(into, bytes).map(|()| true).map_err(|e| e.to_string()),
            None => Ok(false),
        }
    }
}

#[tokio::test]
async fn a_source_with_the_pinned_bytes_lands_with_no_request() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let store = tempfile::tempdir().unwrap();
    let demo = tool(&stand, "tool.tar.gz", Pack::TarGz);
    let calls = AtomicUsize::new(0);
    let source = giving(Some(fixture("tool.tar.gz")), &calls);
    let limits = Limits::default();
    let got = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &limits, &source).await.expect("a fetch");
    assert_eq!(got.how, How::Fetched);
    assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL);
    #[cfg(unix)]
    assert_eq!(mode(&got.path("tool")), 0o755);
    assert_eq!(gets.load(Ordering::SeqCst), 0, "no URL is fetched");
    assert_eq!(names(&store.path().join("demo")).len(), 2, "the lock and the directory alone");

    // A cached directory asks the source for nothing.
    let again = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &limits, &source).await.unwrap();
    assert_eq!(again.how, How::Cached);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_source_with_other_bytes_is_refused_and_no_url_is_tried() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let demo = tool(&stand, "tool.tar.gz", Pack::TarGz);
    let mut same_length = fixture("tool.tar.gz");
    *same_length.last_mut().unwrap() ^= 1;
    let mut longer = fixture("tool.tar.gz");
    longer.push(0);
    for (bytes, says) in [(same_length, "the asset has SHA-256 "), (longer, " bytes, not the pinned ")] {
        let store = tempfile::tempdir().unwrap();
        let calls = AtomicUsize::new(0);
        let source = giving(Some(bytes), &calls);
        let err = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &Limits::default(), &source).await.unwrap_err();
        assert!(matches!(err, Error::Refused(_)), "{err:?}");
        assert!(err.why().starts_with("demo 1.0: the source of the caller: "), "{err}");
        assert!(err.why().contains(says), "{err}");
        nothing_stays(store.path());
    }
    // A link is no regular file.
    #[cfg(unix)]
    {
        let store = tempfile::tempdir().unwrap();
        let target = store.path().join("target");
        std::fs::write(&target, fixture("tool.tar.gz")).unwrap();
        let link = |_: &Asset, into: &Path| {
            std::os::unix::fs::symlink(&target, into).map(|()| true).map_err(|e| e.to_string())
        };
        let err = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &Limits::default(), &link).await.unwrap_err();
        assert!(matches!(err, Error::Refused(_)) && err.why().ends_with("it gives no regular file"), "{err:?}");
        nothing_stays(store.path());
    }
    assert_eq!(gets.load(Ordering::SeqCst), 0, "no URL is fetched");
}

#[tokio::test]
async fn a_source_with_no_bytes_hands_over_to_the_urls() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let demo = tool(&stand, "tool.tar.xz", Pack::TarXz);
    let calls = AtomicUsize::new(0);
    let nothing = giving(None, &calls);
    let store = tempfile::tempdir().unwrap();
    let got = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &Limits::default(), &nothing).await.unwrap();
    assert_eq!((got.how, gets.load(Ordering::SeqCst), calls.load(Ordering::SeqCst)), (How::Fetched, 1, 1));

    // A failed source hands over too; when each URL fails, the line names
    // the source first.
    let failed = |_: &Asset, _: &Path| Err("gh: not logged in\nrun gh auth login".to_string());
    let store = tempfile::tempdir().unwrap();
    let got = fetch_from(&fetcher(), &demo, "x86_64", store.path(), &Limits::default(), &failed).await.unwrap();
    assert_eq!((got.how, gets.load(Ordering::SeqCst)), (How::Fetched, 2));
    let mut gone = demo.clone();
    gone.assets[0].urls = vec![url(&stand, "gone.tar.xz")];
    let store = tempfile::tempdir().unwrap();
    let err = fetch_from(&fetcher(), &gone, "x86_64", store.path(), &Limits::default(), &failed).await.unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    assert!(
        err.why().starts_with("demo 1.0: the source of the caller: gh: not logged in run gh auth login; "),
        "{err}"
    );
    assert!(err.why().ends_with("not found (HTTP 404)"), "{err}");
    nothing_stays(store.path());
}
