//! `GET /v1/layer/<host>/<port>`: the forward road with the resumable layer
//! at the road, for a standard sshd. `/connect/` ends the target's
//! connection when its WebSocket ends; here the road is the far end of the
//! layer (`pod_session`), as a node is for its target: each WebSocket is one
//! link, the target is dialed once, after a new session's handshake, and it
//! waits while the client's link is lost, until a resume on a new link
//! carries the session on, or the layer's deadline passes and the target is
//! shut.
//!
//! The token, the upgrade and the policy are checked before the upgrade, as
//! on `/connect/`, with the same refusals. The layer's secret never crosses
//! the road: each resume proves it, and the path names the target alone. A
//! resume must reach this process, which holds the session, so a client
//! sends each link of a session to the host that opened it, or to the name
//! that this process gives itself in its offer ([`Resumes::offer`]), where
//! several processes share one name. Each link keeps the contract's limits;
//! the layer's heartbeat is payload, and the client moves the session before
//! a link's cap of bytes or of time.
//!
//! A new session is let in before its `ACCEPT`, within the budget of replay
//! buffers, which counts the sessions let in whose target is not dialed yet
//! (`pod_relay_core::ssh::layer::Admission`); one past it is refused in its
//! handshake, before its client sent a byte of it, so that the client can
//! take `/connect/` instead.
//!
//! [`link`] gives the bytes of any carrier of a link to the same sessions,
//! so that a session of the HTTP road can carry a link too.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::Events;
use pod_proxy::http::request::{Request, refusal};
use pod_relay::relay::Relay;
use pod_relay::token::relay_name;
use pod_relay_core::ssh::asked::asked;
use pod_relay_core::ssh::layer::{self, Admission, BUDGET, CHANGES};
use pod_relay_core::ssh::policy::shown;
use pod_relay_core::ssh::routes::path::LAYER as PATH;
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::target::{TOKEN_HEADER, token_of};
use pod_session::budget::{Census, Tell, holders};
use pod_session::far::{self, TARGET_LIMIT};
use pod_session::keep::Keeper;
use pod_session::{OsEntropy, Role, Settings};
use pod_ws::server;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::net::TcpStream;

use super::Ssh;
use super::dial::{plan, target};
use super::egress::Plan;
use super::pump::{AfterClose, pump};
use super::request::answer;

/// Each direction of the pipe between a link's WebSocket and the layer.
const PIPE: usize = 256 * 1024;
/// How often the sessions whose link is lost are checked for the deadline.
const SWEEP_EVERY: Duration = Duration::from_secs(10);

/// The sessions of the road, kept across links, with their targets.
pub struct Resumes {
    keeper: Arc<Keeper<TcpStream>>,
    settings: Settings,
    budget: usize,
    /// The name of this process, for each link of a session, where several
    /// processes share the name that a client was given.
    name: Option<Relay>,
    /// The new sessions let in whose target is not dialed yet.
    admission: Mutex<Admission>,
    sweeping: AtomicBool,
}

impl Default for Resumes {
    fn default() -> Self {
        Resumes::new(Settings::default(), BUDGET)
    }
}

impl std::fmt::Debug for Resumes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Resumes({} kept)", self.keeper.kept())
    }
}

impl Resumes {
    /// Sessions of `settings` (their replay buffer, their deadline), within
    /// `budget` bytes of replay buffers in all; 0 offers no session.
    pub fn new(settings: Settings, budget: usize) -> Resumes {
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let (admission, sweeping) = (Mutex::new(Admission::default()), AtomicBool::new(false));
        Resumes { keeper, settings, budget, name: None, admission, sweeping }
    }

    /// These sessions, with the lines of the layer (a resume, a resume not
    /// taken) to `events`. A session kept before is let go: call it first.
    pub fn told(self, events: Arc<dyn Events>) -> Resumes {
        let keeper = Keeper::new(self.settings.resume_deadline).with_tell(Tell::new(events, CHANGES));
        Resumes { keeper: Arc::new(keeper), ..self }
    }

    /// These sessions, with `name`, this process's own, in the offer: a
    /// name of its certificate that reaches this process alone.
    pub fn named(self, name: Relay) -> Resumes {
        Resumes { name: Some(name), ..self }
    }

    /// The sessions kept with their target, with a link or waiting for one.
    pub fn kept(&self) -> usize {
        self.keeper.kept()
    }

    /// The bytes of replay buffers that the sessions may hold in all.
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// How long a session whose link is lost is kept.
    pub fn deadline(&self) -> Duration {
        self.settings.resume_deadline
    }

    /// The name of this process in the offer, if its owner gave one.
    pub fn name(&self) -> Option<&Relay> {
        self.name.as_ref()
    }

    /// `forward` of `/relays.json`: whether a new session can have room at
    /// all, and the name of this process for each link of one.
    pub fn offer(&self) -> serde_json::Value {
        let host = self.name.as_ref().map(relay_name);
        layer::offer(self.budget, self.settings.replay_capacity, host.as_deref(), None)
    }

    /// One task forgets the sessions whose deadline passed, and shuts their
    /// targets; started with the first link, inside the daemon's runtime.
    fn sweep(&self) {
        if self.sweeping.swap(true, Ordering::SeqCst) {
            return;
        }
        let keeper = Arc::downgrade(&self.keeper);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_EVERY).await;
                let Some(keeper) = keeper.upgrade() else { return };
                keeper.expire().await;
            }
        });
    }

    /// Room for one more new session within the budget, counted until the
    /// keeper holds it ([`Counted`]); else the words of the refusal, which
    /// the owner hears too, by `say`, once a minute at most.
    fn reserve(&self, say: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
        let each = self.settings.replay_capacity;
        let mut admission = self.admission.lock().unwrap_or_else(PoisonError::into_inner);
        let census = self.keeper.census(each);
        let held = match admission.reserve(census.held, each, self.budget) {
            Ok(()) => return Ok(()),
            Err(held) => held,
        };
        let shown = Census { held, live: census.live + admission.waiting(), ..census };
        drop(admission);
        let reason = layer::refusal(shown.sessions(), self.budget, &holders(&shown));
        // The lock of the lines goes before the line is said.
        let said = self.keeper.told().refusal(tokio::time::Instant::now());
        if said {
            say(&format!("layer: {reason}"));
        }
        Err(reason)
    }
}

/// Serve one link of the road on `stream`, `pending` the bytes that came
/// after its head, of a client at `from`, whom its lines name.
pub async fn connect<S>(mut stream: S, head: Request, pending: Vec<u8>, ssh: Arc<Ssh>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let token = token_of(head.header(TOKEN_HEADER), &head.target).filter(|t| ssh.forward_ok(t));
    let client = Ssh::client(from);
    let Some(token) = token else {
        return answer(&mut stream, ssh.refused(&client, 403, "layer: missing or wrong token", None)).await;
    };
    // Each link is a session of its key's, with its budget.
    let meter = match ssh.usage.meter(&token, false) {
        Ok(meter) => meter,
        Err(why) => return answer(&mut stream, ssh.refused(&client, 403, &format!("layer: {why}"), None)).await,
    };
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    // The target and its options, read as `/connect/` reads them: `?family`
    // holds; the dial waits for the layer's handshake whatever the rest say.
    let target = head.target.strip_prefix(PATH).unwrap_or_default();
    let Some(asked) = asked(&format!("/connect/{target}")) else {
        let path = head.target.split('?').next().unwrap_or_default();
        let why = format!("{path}: the path is {PATH}HOST/PORT");
        return answer(&mut stream, refusal(400, &why, &[])).await;
    };
    let of = client.to(&shown(&asked.host, asked.port));
    // A resume's path is checked too: the policy holds for each link.
    let planned = match plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &asked.host, asked.port, asked.family).await {
        Ok(planned) => planned,
        Err(refused) => {
            let said = ssh.refused(&of, refused.status(), &refused.answer(), refused.logged());
            return answer(&mut stream, said).await;
        }
    };
    if stream.write_all(&server::switching(&key)).await.is_err() {
        return;
    }
    ssh.event_of(&of, "upgrade layer");
    let session = Arc::new(server::session(stream, pending, None));
    let theirs = link(&ssh, asked.host, planned, of.clone());
    // A link's Close ends the link alone: the layer's `END` is its half-close.
    pump(session, tokio::io::split(theirs), Vec::new(), ssh, AfterClose::Ends, meter, of).await;
}

/// A new link of the layer to `host`, checked and planned by its carrier:
/// the carrier's end of a pipe whose other end is the layer's, which runs on
/// its own, as the session that it carries outlives the link. `of`, the
/// client and the target that its lines name.
pub fn link(ssh: &Arc<Ssh>, host: String, planned: Plan, of: Of) -> DuplexStream {
    ssh.resumes.sweep();
    let (ours, theirs) = tokio::io::duplex(PIPE);
    let ssh = ssh.clone();
    tokio::spawn(async move {
        let dial_ssh = ssh.clone();
        let open = || async move { target(&host, &planned, &dial_ssh).await };
        serve_link(ours, &ssh, open, &of).await;
    });
    theirs
}

/// The layer on one link: its handshake, then a resume goes on with the
/// target that its session kept, and a new session reaches its target with
/// `open`, after the handshake, so a link that never completes one costs no
/// dial. A new session past the budget is refused in its handshake
/// ([`Resumes::reserve`]); one whose target cannot be reached ends at once,
/// its reason in a `CLOSE`.
async fn serve_link<L, O, F>(link: L, ssh: &Ssh, open: O, of: &Of)
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: FnOnce() -> F,
    F: std::future::Future<Output = Result<TcpStream, String>>,
{
    let resumes = &ssh.resumes;
    let keeper = &resumes.keeper;
    let let_in = AtomicBool::new(false);
    let say = |line: &str| ssh.event(line);
    let room: far::Room<'_> = &|| resumes.reserve(&say).map(|()| let_in.store(true, Ordering::SeqCst));
    let accepted =
        far::accept_with_room(link, Role::NODE, resumes.settings, &keeper.sessions, &mut OsEntropy, Some(room)).await;
    // A session let in is counted until the keeper holds it, or it ended.
    let counted = let_in.load(Ordering::SeqCst).then(|| Counted(&resumes.admission));
    // A link that never completed its handshake, or had no room: nothing
    // to keep.
    let Ok(accepted) = accepted else { return };
    if accepted.established().resumed {
        // The handshake proved the session's secret on this new link.
        ssh.event_of(of, "layer resumed");
        let _ = keeper.run_resumed(accepted).await;
        return;
    }
    match tokio::time::timeout(TARGET_LIMIT, open()).await {
        Ok(Ok(target)) => {
            // The keeper charges it from here on.
            drop(counted);
            keeper.run_new(accepted, target).await;
        }
        Ok(Err(why)) => {
            accepted.close(&format!("the relay could not reach its target: {why}"), &keeper.sessions).await;
        }
        Err(_) => {
            let reason = format!("the target did not answer the relay within {} s", TARGET_LIMIT.as_secs());
            accepted.close(&reason, &keeper.sessions).await;
        }
    }
}

/// A new session let in, counted in the budget until the keeper charges it.
struct Counted<'a>(&'a Mutex<Admission>);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    #[test]
    fn the_default_keeps_a_session_for_the_layers_deadline_within_the_budget() {
        let resumes = Resumes::default();
        let deadline = pod_session::resume::RESUME_DEADLINE;
        assert_eq!((resumes.budget(), resumes.deadline()), (BUDGET, deadline));
        assert_eq!((resumes.kept(), resumes.name()), (0, None));
        assert_eq!(resumes.offer(), serde_json::json!({ "layer": true, "host": null }));
    }

    /// The process names itself in the offer, where its owner gave a name,
    /// and the client of `pod-relay` reads it so; a budget with no room for
    /// one session offers no road.
    #[test]
    fn the_offer_names_this_process_and_a_budget_of_none_offers_nothing() {
        let name = Relay { host: "relay-2.relay.example.org".into(), port: 443 };
        let named = Resumes::default().named(name.clone());
        assert_eq!(named.offer(), serde_json::json!({ "layer": true, "host": "relay-2.relay.example.org" }));
        let on_a_port = Resumes::default().named(Relay { port: 8443, ..name });
        assert_eq!(on_a_port.offer()["host"], "relay-2.relay.example.org:8443");
        let doc = format!(r#"{{"forward":{}}}"#, on_a_port.offer());
        let asked = Relay { host: "relay.example.org".into(), port: 443 };
        let read = pod_relay::forward_layer::offer::of(doc.as_bytes(), &asked);
        assert_eq!(read.holder(&asked), Relay { host: "relay-2.relay.example.org".into(), port: 8443 });
        let none = Resumes::new(Settings::default(), 0);
        assert_eq!(none.offer()["layer"], false);
        let short = Resumes::new(Settings::default(), 4 * MIB - 1);
        assert_eq!(short.offer()["layer"], false, "less than one buffer holds no session");
    }

    /// Two sessions let in at once do not pass the budget together: each
    /// counts until the keeper charges it, and a refused one counts nothing;
    /// the owner hears the refusal.
    #[tokio::test]
    async fn a_new_session_counts_until_its_target_is_dialed() {
        let resumes = Resumes::new(Settings::default(), 8 * MIB);
        let said = Mutex::new(Vec::new());
        let say = |line: &str| said.lock().unwrap().push(line.to_string());
        assert_eq!(resumes.reserve(&say), Ok(()));
        let first = Counted(&resumes.admission);
        assert_eq!(resumes.reserve(&say), Ok(()));
        let words = resumes.reserve(&say).unwrap_err();
        let head = "this relay keeps 2 resumable sessions (8 MiB of replay buffers): 2 with a link";
        assert!(words.starts_with(head), "{words}");
        assert!(words.ends_with(CHANGES), "{words}");
        assert_eq!(resumes.admission.lock().unwrap().waiting(), 2, "the refused one counts nothing");
        assert_eq!(*said.lock().unwrap(), vec![format!("layer: {words}")], "the owner hears it");
        drop(first);
        assert_eq!(resumes.admission.lock().unwrap().waiting(), 1);
        assert_eq!(resumes.reserve(&say), Ok(()), "room again");
    }
}
