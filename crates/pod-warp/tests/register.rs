//! The registration against the stand-in API on the loopback, through the
//! HTTP client of the caller: the bases of the API in turn, the two calls,
//! the identity file, a refused identity, the limit of new devices, and
//! the account calls.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use pod_core::{Class, Report};
use pod_proxy::client::Request;
use pod_testkit::stand::{self, Answer};
use pod_warp::store::{self, IdentityFile};
use pod_warp::{DeviceHints, Warp};

/// An API on the loopback that answers each request with `status`.
fn answering(status: u16) -> String {
    let stand = stand::http(move |_| Answer::new(status, "{}")).unwrap();
    format!("http://{}", stand.addr())
}

/// A base where nothing listens.
fn dead_base() -> String {
    format!("http://{}", common::dead())
}

/// The stand-in API and its base.
fn stand_in() -> (stand::warp::Api, String) {
    let api = stand::warp::Api::new(
        "-----BEGIN PUBLIC KEY-----\nAA==\n-----END PUBLIC KEY-----\n",
        "192.0.2.1",
        "2001:db8::1",
    );
    let served = stand::http(api.handler()).unwrap();
    (api, format!("http://{}", served.addr()))
}

/// A request of the API for `send`, as the crate makes one.
fn get() -> Request {
    let url = format!("{}/{}/reg/x", pod_warp::service::api_base(), pod_warp::service::api_version());
    Request::new("GET", url).timeout(Duration::from_secs(5))
}

/// The second base answers after a dial failure or a 5xx of the first; a
/// 4xx of the first is its answer.
#[tokio::test]
async fn the_second_api_host_answers_after_a_failure() {
    pod_testkit::need_loopback!();
    let (good, busy, refused, dead) = (answering(200), answering(503), answering(403), dead_base());
    let api = |bases: &[&String]| common::api("").with_bases(bases.iter().map(|b| b.to_string()).collect());
    let first = api(&[&dead, &good]);
    assert_eq!(first.answered(), None);
    let answer = first.send(get()).await.unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(first.clone().answered().as_ref(), Some(&good), "the base that answered is kept");
    let answer = api(&[&busy, &good]).send(get()).await.unwrap();
    assert_eq!(answer.status, 200);
    let answer = api(&[&refused, &good]).send(get()).await.unwrap();
    assert_eq!(answer.status, 403, "a 4xx is an answer");
    let answer = api(&[&good, &busy]).send(get()).await.unwrap();
    assert_eq!(answer.status, 200);
    let err = api(&[&busy, &dead]).send(get()).await.expect_err("each base failed");
    assert!(err.chain().contains("HTTP 503"), "{}", err.chain());
}

/// When each base fails at the same hop (a proxy that does not answer),
/// the failure names the proxy once and the bases in one list
/// (PodUtils/podnet#658).
#[tokio::test]
async fn each_api_host_failed_at_the_proxy_names_it_once() {
    pod_testkit::need_loopback!();
    let proxy = pod_proxy::Proxy::parse(&format!("http://{}", common::dead())).unwrap();
    let dialer = pod_proxy::Dialer::new(
        pod_proxy::Settings::new("podnet", pod_proxy::ProxyChoice::Via(proxy)),
        std::sync::Arc::new(pod_proxy::resolve::System::new()),
    );
    let tls = pod_tls::Context::new(common::provider(), pod_tls::Settings::new(pod_tls::Words::new("podnet")));
    let client = pod_proxy::Client::new(std::sync::Arc::new(tls), std::sync::Arc::new(dialer));
    let bases = vec!["https://api.one.example".to_string(), "https://api.two.example".to_string()];
    let err = pod_warp::Api::new(client).with_bases(bases).send(get()).await.expect_err("each base failed");
    let chain = err.chain();
    assert_eq!(chain.matches("could not reach the proxy").count(), 1, "{chain}");
    assert!(chain.contains("https://api.one.example, https://api.two.example"), "{chain}");
    assert_eq!(err.class, Class::Unavailable, "{chain}");
}

// PodUtils/podnet@T-241: the registration POST may have made a device. Any
// answer is final; only a failure with no answer goes to the second host.
#[tokio::test]
async fn a_503_on_the_post_is_not_sent_to_the_second_host() {
    pod_testkit::need_loopback!();
    let (good, busy, dead) = (answering(200), answering(503), dead_base());
    let post = || {
        let url = format!("{}/{}/reg", pod_warp::service::api_base(), pod_warp::service::api_version());
        Request::new("POST", url).timeout(Duration::from_secs(5))
    };
    let api = |bases: Vec<String>| common::api("").with_bases(bases);
    let answer = api(vec![busy, good.clone()]).send(post()).await.unwrap();
    assert_eq!(answer.status, 503, "an answer of the service is final");
    let answer = api(vec![dead, good]).send(post()).await.unwrap();
    assert_eq!(answer.status, 200, "no answer: the second host");
}

/// An API on the loopback that answers the first `fails` requests with
/// `status` and `Retry-After: 0`, and then 200; and the count of requests.
fn failing_then_good(status: u16, fails: usize) -> (String, Arc<AtomicUsize>) {
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    let stand = stand::http(move |_| {
        if count.fetch_add(1, Ordering::SeqCst) < fails {
            Answer::new(status, "{}").header("Retry-After", "0")
        } else {
            Answer::new(200, "{}")
        }
    })
    .unwrap();
    (format!("http://{}", stand.addr()), seen)
}

/// A request of the API with `method` at `/reg/x`.
fn call(method: &'static str) -> Request {
    let url = format!("{}/{}/reg/x", pod_warp::service::api_base(), pod_warp::service::api_version());
    Request::new(method, url).timeout(Duration::from_secs(5))
}

// PodUtils/podnet#830: a 5xx of an idempotent call on the one (or the last)
// host gets one second try on that host; a POST and a 4xx do not.
#[tokio::test]
async fn the_last_api_host_is_tried_again_after_a_5xx_of_an_idempotent_call() {
    pod_testkit::need_loopback!();
    for method in ["GET", "PATCH", "DELETE"] {
        let (base, seen) = failing_then_good(500, 1);
        let api = common::api("").with_bases(vec![base.clone()]);
        let answer = api.send(call(method)).await.unwrap();
        assert_eq!(answer.status, 200, "{method}: the second try answers");
        assert_eq!(seen.load(Ordering::SeqCst), 2, "{method}: two requests");
        assert_eq!(api.answered().as_ref(), Some(&base), "{method}");
    }
    let (base, seen) = failing_then_good(503, 5);
    let answer = common::api("").with_bases(vec![base]).send(call("PATCH")).await.unwrap();
    assert_eq!(answer.status, 503, "the answer of the second try");
    assert_eq!(seen.load(Ordering::SeqCst), 2, "one second try only");
    let (busy, first) = failing_then_good(500, 5);
    let (last, second) = failing_then_good(500, 1);
    let answer = common::api("").with_bases(vec![busy, last]).send(call("GET")).await.unwrap();
    assert_eq!(answer.status, 200, "the last host is tried again");
    assert_eq!((first.load(Ordering::SeqCst), second.load(Ordering::SeqCst)), (1, 2));
    let (refused, seen) = failing_then_good(403, 1);
    let answer = common::api("").with_bases(vec![refused]).send(call("GET")).await.unwrap();
    assert_eq!((answer.status, seen.load(Ordering::SeqCst)), (403, 1), "a 4xx is an answer");
}

#[tokio::test]
async fn a_5xx_of_the_api_post_is_not_tried_again() {
    pod_testkit::need_loopback!();
    let (base, seen) = failing_then_good(500, 1);
    let answer = common::api("").with_bases(vec![base]).send(call("POST")).await.unwrap();
    assert_eq!(answer.status, 500, "a second POST can make a second device");
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

/// A device registers with the two calls, as the Android client sends
/// them, and its record is saved with mode 0600; the next run reads the
/// file and makes no second device.
#[tokio::test]
async fn a_device_registers_enrols_and_is_resumed_from_its_file() {
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    let dir = common::scratch("register");
    let file = IdentityFile::new(dir.join("warp.json"));
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let warp = Warp::register_or_load(settings.clone(), &file).await.unwrap();
    assert_eq!((stand_in.asked("POST"), stand_in.asked("PATCH")), (1, 1));
    assert_eq!(warp.device().tunnel_type, "masque");
    assert_eq!(warp.device().token, "stand-in-token-1", "the token of the POST is kept");
    assert_eq!(stand_in.enrolled(), [warp.identity().spki_b64()]);
    assert_eq!(warp.device().masque_endpoints().len(), 2);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file.path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let again = Warp::register_or_load(settings, &file).await.unwrap();
    assert_eq!(stand_in.asked("POST"), 1, "no second device");
    assert_eq!(again.identity().spki_der(), warp.identity().spki_der());
    assert_eq!(again.device().id, warp.device().id);
}

/// A file that other users can read is refused with exit 71, and no
/// registration follows it (PodUtils/podnet@T-173, PodUtils/podnet#800).
#[cfg(unix)]
#[tokio::test]
async fn a_loose_identity_leads_to_no_registration() {
    use std::os::unix::fs::PermissionsExt as _;
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    let dir = common::scratch("loose");
    let path = dir.join("warp.json");
    std::fs::write(&path, "{}").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let err = Warp::register_or_load(settings, &IdentityFile::new(&path)).await.err().unwrap();
    assert_eq!((err.class, err.class.exit_code()), (Class::Permission, 71), "{}", err.chain());
    assert_eq!(stand_in.asked("POST"), 0);
    assert_eq!(std::fs::read(&path).unwrap(), b"{}");
}

/// PodUtils/podnet@T-173: a file of another user is a `Permission` failure
/// (exit 71, PodUtils/podnet#800) and leads to no registration; with the consent of the caller
/// it reads, and nothing writes to it. A real foreign owner needs root: as
/// another user the test has no subject.
#[cfg(unix)]
#[tokio::test]
async fn a_refused_identity_leads_to_no_registration() {
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    let dir = common::scratch("foreign");
    let path = dir.join("warp.json");
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let warp = Warp::register_or_load(settings.clone(), &IdentityFile::new(&path)).await.unwrap();
    // SAFETY: geteuid has no precondition.
    if unsafe { libc::geteuid() } != 0 || std::os::unix::fs::chown(&path, Some(54321), None).is_err() {
        return;
    }
    let before = std::fs::read(&path).unwrap();
    let err = Warp::register_or_load(settings.clone(), &IdentityFile::new(&path)).await.err().unwrap();
    assert_eq!((err.class, err.class.exit_code()), (Class::Permission, 71), "{}", err.chain());
    assert_eq!(stand_in.asked("POST"), 1, "no second registration");
    // The lock of the first registration stays; a read of a foreign file
    // takes no lock.
    std::fs::remove_file(dir.join("warp.json.lock")).unwrap();
    let mut file = IdentityFile::new(&path);
    file.foreign = pod_warp::Foreign::Allow;
    let read = Warp::register_or_load(settings, &file).await.unwrap();
    assert_eq!(read.identity().spki_der(), warp.identity().spki_der());
    assert_eq!(std::fs::read(&path).unwrap(), before, "nothing writes to a foreign file");
    assert!(!dir.join("warp.json.lock").exists(), "no lock beside a foreign file");
}

// PodUtils/podnet issue 187: a 429 of the registration names the remedy,
// and is a temporary failure (exit 75).
#[tokio::test]
async fn a_429_on_registration_names_the_remedy() {
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    stand_in.fail_post(Some(429));
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let err = Warp::register(settings).await.err().unwrap();
    assert_eq!(err.class, Class::TempFail);
    assert!(err.to_string().contains("reuse a saved identity"), "{err}");
    assert_eq!(stand_in.asked("PATCH"), 0);
}

/// The account calls: the account with its license hidden, a license, a
/// new key, and the removal of the device.
#[tokio::test]
async fn the_account_calls_hide_the_license_and_rotate_the_key() {
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let mut warp = Warp::register(settings).await.unwrap();
    let account = warp.account().await.unwrap();
    assert_eq!(account["license"], "<hidden>");
    let err = warp.set_license("short").await.unwrap_err();
    assert_eq!(err.class, Class::Usage, "a key that the API refused: {}", err.chain());
    let account = warp.set_license("abcdefgh-12345678").await.unwrap();
    assert_eq!(account["license"], "<hidden>");
    // The stand-in gives `limited` with no premium data: no WARP+
    // (PodUtils/podnet#804, ask 2).
    assert_eq!(pod_warp::identity::warp_plus_label(&account), "no");
    let old = warp.identity().spki_b64();
    warp.rotate_key().await.unwrap();
    assert_ne!(warp.identity().spki_b64(), old);
    assert_eq!(stand_in.enrolled(), [warp.identity().spki_b64()]);
    warp.delete().await.unwrap();
    assert_eq!(stand_in.devices(), 0);
}

/// The hints go into the bodies: the model and the locale of the POST, the
/// name of the PATCH.
#[tokio::test]
async fn the_hints_of_a_device_go_into_the_bodies() {
    pod_testkit::need_loopback!();
    let api = stand::warp::Api::new("", "192.0.2.1", "");
    let served = stand::http(api.handler()).unwrap();
    let (mut settings, _) = common::settings(&format!("http://{}", served.addr()), common::Moved::new(Vec::new()));
    settings.hints =
        DeviceHints { name: Some("ci-runner-7".into()), model: Some("Linux".into()), locale: Some("de_DE".into()) };
    settings.report = Report::default();
    Warp::register(settings).await.unwrap();
    let all = format!("{}\n{}", api.bodies("POST").join(""), api.bodies("PATCH").join(""));
    for part in [r#""model":"Linux""#, r#""locale":"de_DE""#, r#""name":"ci-runner-7""#, r#""key_type":"secp256r1""#] {
        assert!(all.contains(part), "{part} is not in {all}");
    }
    assert_eq!(store::LOCK_WAIT.as_secs(), 60);
}

/// The token of a team goes into the POST of a registration as
/// `CF-Access-Jwt-Assertion`, and into no other request; the `Debug` form
/// of the API does not show it.
#[tokio::test]
async fn the_token_of_a_team_goes_into_the_post_alone() {
    pod_testkit::need_loopback!();
    let api = stand::warp::Api::new("", "192.0.2.1", "");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (handler, kept) = (api.handler(), seen.clone());
    let served = stand::http(move |request| {
        let team = request.header("cf-access-jwt-assertion").map(str::to_string);
        kept.lock().unwrap().push((request.method.clone(), team));
        handler(request)
    })
    .unwrap();
    let (mut settings, _) = common::settings(&format!("http://{}", served.addr()), common::Moved::new(Vec::new()));
    settings.api = settings.api.with_team("team-token-of-the-test");
    assert!(!format!("{:?}", settings.api).contains("team-token-of-the-test"));
    settings.report = Report::default();
    Warp::register(settings).await.unwrap();
    let seen = seen.lock().unwrap().clone();
    let post = seen.iter().find(|(method, _)| method == "POST").expect("a POST");
    assert_eq!(post.1.as_deref(), Some("team-token-of-the-test"));
    assert!(seen.iter().filter(|(method, _)| method != "POST").all(|(_, team)| team.is_none()), "{seen:?}");
}

/// The stand-in `api` behind a base that changes its answers to `method`:
/// while `on` is true, the first text of each pair becomes the second.
fn altered(
    api: &stand::warp::Api,
    method: &'static str,
    pairs: &'static [(&'static str, &'static str)],
    on: &Arc<AtomicBool>,
) -> String {
    let (handler, on) = (api.handler(), on.clone());
    let served = stand::http(move |request| {
        let mut answer = handler(request);
        if on.load(Ordering::SeqCst) && request.method == method {
            let mut body = String::from_utf8(std::mem::take(&mut answer.body)).unwrap();
            for (from, to) in pairs {
                assert!(body.contains(from), "{from} is not in {body}");
                body = body.replace(from, to);
            }
            answer.body = body.into_bytes();
        }
        answer
    })
    .unwrap();
    format!("http://{}", served.addr())
}

/// PodUtils/podnet#1075: a device of a team registers with the names and the
/// types of a real answer (`account.managed` is a word), and its file is read
/// again with no second device.
#[tokio::test]
async fn a_team_device_registers_with_the_form_of_a_real_answer() {
    pod_testkit::need_loopback!();
    let (stand_in, base) = stand_in();
    stand_in.serve_team("Example Org");
    let dir = common::scratch("team");
    let file = IdentityFile::new(dir.join("warp.json"));
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let warp = Warp::register_or_load(settings.clone(), &file).await.unwrap();
    let again = Warp::register_or_load(settings, &file).await.unwrap();
    assert_eq!((stand_in.asked("POST"), stand_in.asked("PATCH")), (1, 1));
    for device in [warp.device(), again.device()] {
        assert_eq!(device.account.account_type, "team");
        assert_eq!(device.account.managed, "not_api_managed");
        assert_eq!(device.account.organization, "Example Org");
        assert_eq!(device.config.peers[0].endpoint.ports, [443, 500, 1701, 4500]);
        assert_eq!(device.token, "stand-in-token-1");
    }
}

/// PodUtils/podnet#1075: a field of an unknown form in each answer costs that
/// field. The device registers one time and its file is complete.
#[tokio::test]
async fn a_broken_field_costs_a_warning_and_not_the_device() {
    pod_testkit::need_loopback!();
    const PAIRS: &[(&str, &str)] =
        &[(r#""account_type":"free""#, r#""account_type":{"plan":1}"#), (r#""client_id":"AQID""#, r#""client_id":7"#)];
    for method in ["POST", "PATCH"] {
        let (stand_in, _) = stand_in();
        let on = Arc::new(AtomicBool::new(true));
        let base = altered(&stand_in, method, PAIRS, &on);
        let dir = common::scratch("broken-field");
        let file = IdentityFile::new(dir.join("warp.json"));
        let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
        let warp = Warp::register_or_load(settings.clone(), &file).await.unwrap();
        assert_eq!(warp.device().token, "stand-in-token-1", "{method}");
        assert_eq!(warp.device().masque_endpoints().len(), 2, "{method}");
        // The answer to the other call has the two fields.
        assert_eq!(warp.device().config.client_id, "AQID", "{method}");
        assert_eq!(warp.device().account.account_type, "free", "{method}");
        let again = Warp::register_or_load(settings, &file).await.unwrap();
        assert_eq!(again.device().id, warp.device().id, "{method}");
        assert_eq!((stand_in.asked("POST"), stand_in.devices()), (1, 1), "{method}: one device");
    }
}

/// PodUtils/podnet#1075: an enrolment whose answer has no front door that
/// reads keeps the created device. The next run enrols the same device.
#[tokio::test]
async fn an_enrolment_with_no_readable_door_is_finished_by_the_next_run() {
    pod_testkit::need_loopback!();
    let (stand_in, _) = stand_in();
    let on = Arc::new(AtomicBool::new(true));
    let base = altered(&stand_in, "PATCH", &[(r#""peers":["#, r#""peers":"none","other":["#)], &on);
    let dir = common::scratch("no-door");
    let file = IdentityFile::new(dir.join("warp.json"));
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let err = Warp::register_or_load(settings.clone(), &file).await.err().unwrap();
    assert_eq!(err.class, Class::Protocol, "{}", err.chain());
    assert!(err.chain().contains("config.peers"), "the field has its name: {}", err.chain());
    assert!(!err.chain().contains("stand-in-token"), "{}", err.chain());
    assert_eq!(store::load(&file).err().unwrap().class, Class::Config, "the record is not complete");
    on.store(false, Ordering::SeqCst);
    let warp = Warp::register_or_load(settings, &file).await.unwrap();
    assert_eq!((stand_in.asked("POST"), stand_in.asked("PATCH")), (1, 2), "the same device");
    assert_eq!(warp.device().masque_endpoints().len(), 2);
    assert_eq!((stand_in.asked("DELETE"), stand_in.devices()), (0, 1));
}

/// A registration that keeps no file removes its device when the enrolment
/// fails: the caller gets no record that can remove it.
#[tokio::test]
async fn a_failed_enrolment_with_no_file_leaves_no_device() {
    pod_testkit::need_loopback!();
    let (stand_in, _) = stand_in();
    let on = Arc::new(AtomicBool::new(true));
    let base = altered(&stand_in, "PATCH", &[(r#""peers":["#, r#""peers":"none","other":["#)], &on);
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let err = Warp::register(settings).await.err().unwrap();
    assert!(err.chain().contains("config.peers"), "{}", err.chain());
    assert_eq!((stand_in.asked("POST"), stand_in.asked("DELETE"), stand_in.devices()), (1, 1, 0));
}

/// A record read again keeps the door and the tunnel type of the last one
/// when the answer has none that reads. A saved record with no tunnel type
/// leads to a second device at the next start.
#[tokio::test]
async fn a_refresh_keeps_the_door_and_the_tunnel_type_that_its_answer_lost() {
    pod_testkit::need_loopback!();
    let (stand_in, _) = stand_in();
    let on = Arc::new(AtomicBool::new(false));
    const PAIRS: &[(&str, &str)] =
        &[(r#""peers":["#, r#""peers":"none","other":["#), (r#""tunnel_type":"masque""#, r#""tunnel_type":null"#)];
    let base = altered(&stand_in, "GET", PAIRS, &on);
    let (settings, _) = common::settings(&base, common::Moved::new(Vec::new()));
    let mut warp = Warp::register(settings).await.unwrap();
    let doors = warp.doors();
    assert_eq!(doors.len(), 2);
    on.store(true, Ordering::SeqCst);
    warp.refresh().await.unwrap();
    assert_eq!(stand_in.asked("GET"), 1);
    assert_eq!(warp.doors(), doors);
    assert_eq!(warp.device().tunnel_type, "masque");
    assert_eq!(warp.device().token, "stand-in-token-1");
}
