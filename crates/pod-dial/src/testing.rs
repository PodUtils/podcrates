//! What the tests share: a real `podportal`, a road to it that a test can cut
//! or stop, a target, and the config and the route of a client.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::Event;
use pod_portal::{Form, Portal, Settings, Token};
use pod_proxy::{Dialer, ProxyChoice};
use pod_ws::{Trust, Way};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::hold::Times;
use crate::{Config, Route, Stream, Target};

/// A made-up token.
pub(crate) const TOKEN: &str = "a-made-up-token-of-a-test";
/// The first bytes of a client of SSH.
pub(crate) const HELLO: &[u8] = b"SSH-2.0-client\r\n";
/// What the target says to its first bytes.
pub(crate) const BANNER: &[u8] = b"SSH-2.0-target\r\n";

/// `future`, which must end within the longest wait of a test.
pub(crate) async fn soon<T>(what: &str, future: impl Future<Output = T>) -> T {
    let limit = pod_testkit::host::scaled(Duration::from_secs(20));
    tokio::time::timeout(limit, future).await.unwrap_or_else(|_| panic!("{what}: not in time"))
}

/// Until `done` holds.
pub(crate) async fn until(what: &str, done: impl Fn() -> bool) {
    soon(what, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
}

/// A directory of one test, private, and removed at the end.
pub(crate) struct Dir(pub(crate) PathBuf);

impl Dir {
    pub(crate) fn new(name: &str) -> Dir {
        let dir = pod_testkit::host::socket_dir(&format!("pod-dial-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        pod_core::files::private_dir(&dir).unwrap();
        Dir(dir)
    }

    /// A private file of `text`.
    pub(crate) fn file(&self, leaf: &str, text: &str) -> PathBuf {
        let path = self.0.join(leaf);
        let _ = std::fs::remove_file(&path);
        std::io::Write::write_all(&mut pod_core::files::create_new_private(&path).unwrap(), text.as_bytes()).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A target that waits for its first bytes, says [`BANNER`], and then sends
/// each byte back. It keeps the first bytes of each connection.
pub(crate) struct Host {
    pub(crate) at: SocketAddr,
    pub(crate) first: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Host {
    pub(crate) async fn new() -> Host {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let first = Arc::new(Mutex::new(Vec::new()));
        let seen = first.clone();
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = listener.accept().await {
                let seen = seen.clone();
                tokio::spawn(async move {
                    let mut got = vec![0; 1 << 16];
                    let n = tcp.read(&mut got).await.unwrap_or(0);
                    seen.lock().unwrap().push(got[..n].to_vec());
                    let _ = tcp.write_all(BANNER).await;
                    let (mut read, mut write) = tcp.split();
                    let _ = tokio::io::copy(&mut read, &mut write).await;
                });
            }
        });
        Host { at, first }
    }

    pub(crate) fn logins(&self) -> usize {
        self.first.lock().unwrap().len()
    }
}

/// A login over `stream`: the hello, the banner, and an echo.
pub(crate) async fn login(stream: &mut Stream) {
    stream.write_all(HELLO).await.unwrap();
    talk(stream).await;
}

/// The banner, then an echo.
pub(crate) async fn talk(stream: &mut Stream) {
    let mut got = [0; BANNER.len()];
    soon("the banner", stream.read_exact(&mut got)).await.unwrap();
    assert_eq!(got, BANNER);
    stream.write_all(b"ping").await.unwrap();
    let mut got = [0; 4];
    soon("the echo", stream.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"ping");
}

/// The settings of a server with [`TOKEN`] in `X-Token` and the target `vm`.
pub(crate) fn settings(vm: SocketAddr) -> Settings {
    let target = pod_portal::Target::parse(&format!("vm={vm}"), false).unwrap();
    let settings = Settings::new(Token::new("X-Token", Form::Text, TOKEN).unwrap(), vec![target]);
    Settings { ping: Duration::from_millis(500), ..settings }
}

/// A `podportal` on a port of the loopback.
pub(crate) struct Served {
    pub(crate) at: SocketAddr,
    pub(crate) portal: Arc<Portal>,
    listener: std::net::TcpListener,
    accepts: JoinHandle<()>,
}

impl Served {
    pub(crate) async fn new(settings: Settings) -> Served {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        Served::on(listener, settings)
    }

    /// A server at `at`, where nobody listened before.
    #[cfg(unix)]
    pub(crate) fn at(at: SocketAddr, settings: Settings) -> Served {
        Served::on(std::net::TcpListener::bind(at).unwrap(), settings)
    }

    fn on(listener: std::net::TcpListener, settings: Settings) -> Served {
        let at = listener.local_addr().unwrap();
        let portal = Portal::new(settings, Arc::new(|_: &pod_portal::Note| {})).expect("good settings");
        let ours = listener.try_clone().unwrap();
        // On Windows a copy of a socket waits, whatever the first one does.
        ours.set_nonblocking(true).unwrap();
        let ours = TcpListener::from_std(ours).unwrap();
        let accepts = tokio::spawn(portal.clone().serve(ours));
        Served { at, portal, listener, accepts }
    }

    /// A new server takes the listener, while this one still carries what it has.
    #[cfg(unix)]
    pub(crate) fn beside(&self, settings: Settings) -> Served {
        self.accepts.abort();
        Served::on(self.listener.try_clone().unwrap(), settings)
    }

    /// A new server takes the listener, as `podportal serve --replace` does.
    pub(crate) async fn replaced(self, settings: Settings) -> Served {
        self.accepts.abort();
        let new = Served::on(self.listener, settings);
        self.portal.hand_over().await;
        new
    }
}

/// What a [`Road`] was told.
#[derive(Clone, Copy, Default)]
struct Does {
    /// The cuts so far: each one ends the connections from before it.
    cuts: usize,
    /// No byte goes on, and no end comes.
    stopped: bool,
    /// Each connection ends at once.
    blocked: bool,
}

/// A road to a server that a test can cut or stop.
pub(crate) struct Road {
    pub(crate) at: SocketAddr,
    does: watch::Sender<Does>,
}

impl Road {
    pub(crate) async fn to(server: SocketAddr) -> Road {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let (does, now) = watch::channel(Does::default());
        tokio::spawn(async move {
            while let Ok((mut near, _)) = listener.accept().await {
                let mut now = now.clone();
                let cuts = now.borrow().cuts;
                if now.borrow().blocked {
                    continue;
                }
                tokio::spawn(async move {
                    let mut far = TcpStream::connect(server).await.unwrap();
                    let mut copy = std::pin::pin!(tokio::io::copy_bidirectional(&mut near, &mut far));
                    loop {
                        tokio::select! {
                            biased;
                            told = now.wait_for(|does| does.stopped || does.cuts > cuts) => {
                                if told.is_err() {
                                    // The road of a test that ended carries nothing.
                                    return;
                                }
                            }
                            _ = &mut copy => return,
                        }
                        // A line that stands still: the bytes wait, and go on later.
                        let goes_on = now.wait_for(|does| !does.stopped || does.cuts > cuts).await.is_ok();
                        if !goes_on || now.borrow().cuts > cuts {
                            return;
                        }
                    }
                });
            }
        });
        Road { at, does }
    }

    /// End each connection. A later one is carried.
    pub(crate) fn cut(&self) {
        self.does.send_modify(|does| *does = Does { cuts: does.cuts + 1, stopped: false, blocked: false });
    }

    /// End each connection, and each later one, until [`Road::open`].
    pub(crate) fn block(&self) {
        self.does.send_modify(|does| *does = Does { cuts: does.cuts + 1, stopped: false, blocked: true });
    }

    pub(crate) fn open(&self) {
        self.does.send_modify(|does| (does.blocked, does.stopped) = (false, false));
    }

    /// Stop each connection with no word, a later one too, until [`Road::open`].
    pub(crate) fn stop(&self) {
        self.does.send_modify(|does| does.stopped = true);
    }
}
/// The events of a client.
#[derive(Clone, Default)]
pub(crate) struct Told(Arc<Mutex<Vec<Event>>>);

impl Told {
    pub(crate) fn count(&self, kind: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|event| event.kind == kind).count()
    }

    pub(crate) fn text(&self) -> String {
        self.0.lock().unwrap().iter().map(|event| format!("{} {}\n", event.kind, event.text)).collect()
    }

    /// Until `kind` came `count` times.
    pub(crate) async fn until(&self, kind: &str, count: usize) {
        let what = format!("{kind} {count} times");
        until(&what, || self.count(kind) >= count).await;
    }
}

/// A way with TLS on ring.
pub(crate) fn way(proxy: ProxyChoice) -> Way {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-dial")));
    let dialer = Dialer::new(pod_proxy::Settings::new("pod-dial", proxy), Arc::new(pod_proxy::resolve::System::new()));
    Way::new(Arc::new(tls), Arc::new(dialer), "pod-dial/test")
}

/// A route with no proxy, and its events.
pub(crate) fn route() -> (Route, Told) {
    let told = Told::default();
    let sink = told.clone();
    let route = Route::new(way(ProxyChoice::Direct), Trust::Default);
    let events = Arc::new(move |event: Event| sink.0.lock().unwrap().push(event));
    (Route { events, variables: Arc::new(|name: &str| std::env::var_os(name)), ..route }, told)
}

/// A client of the target `vm` of the server at `at`, with the token in a file.
pub(crate) fn client(dir: &Dir, at: SocketAddr) -> (Target, Told) {
    dir.file("token", &format!("{TOKEN}\n"));
    of(dir, &format!(r#"{{"url": "ws://{at}/ws", "headers": {{"X-Token": {{"file": "token"}}}}}}"#))
}

/// A client with the config `json`.
pub(crate) fn of(dir: &Dir, json: &str) -> (Target, Told) {
    let config = Config::parse(json.as_bytes(), &dir.0).unwrap();
    let (route, told) = route();
    (Target::new(Arc::new(config), "vm", route).unwrap(), told)
}

/// `target` with other times for its connection that waits.
pub(crate) fn timed(mut target: Target, times: Times) -> Target {
    Arc::get_mut(&mut target.0).expect("a new target").place.times = times;
    target
}
