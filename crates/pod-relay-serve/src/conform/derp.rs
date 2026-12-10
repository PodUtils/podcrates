//! The DERP exchange of the ts relay: two keys log in (the client of
//! `pod-derp`), and a link carries bytes between them. The relay admits
//! known keys alone and closes the login of another key with `1008 not
//! authorized`. Its contract gives a self-service admission at the origin of
//! the deployment (`POST /v1/admit`), which the Worker takes at once in one
//! isolate and the middlewares within about 2 minutes. So the run admits its
//! two keys at the start, and a refused login tries again until that time
//! has passed.

use std::sync::Arc;
use std::time::Duration;

use pod_core::Class;
use pod_core::entropy::OsEntropy;
use pod_relay_core::contract::{facts, ts};
use pod_relay_core::docs::{self, Kind};
use pod_relay_core::middleware::Relay;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;

use super::web::{Web, answered};
use super::{Host, Row, Verdict, row};

/// The life of an admission of the run: the whole run, and short.
pub const ADMIT_TTL_S: u64 = 900;

/// How long after its admission a host may refuse a key: a middleware reads
/// the list of the deployment each 60 s and takes a key within about 2
/// minutes.
pub const ADMIT_WAIT: Duration = Duration::from_secs(150);

/// The time between two logins of a key that the host refused.
const AGAIN: Duration = Duration::from_secs(5);

/// The answer of the place of the admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admit {
    Yes,
    /// The place has no admission road (`404`, `405`): the words.
    Absent(String),
    /// The admission failed: the words.
    Failed(String),
}

/// The two keys of the DERP exchange of the hosts of one place of admission.
pub struct Admitted {
    /// The authority of the place.
    pub place: String,
    keys: Option<[Arc<pod_derp::Secret>; 2]>,
    at: Instant,
    pub admit: Admit,
}

/// The place of the admission of `host`: the origin of its deployment of
/// the facts, else the host itself.
pub fn place(host: &Host) -> Host {
    let deployments = facts::own();
    match docs::site(&deployments, Some(&host.name)) {
        Some(site) if site.relay == Relay::Ts && site.deployment.origin != host.name => {
            Host { relay: Relay::Ts, kind: Kind::Worker, name: site.deployment.origin.clone(), port: 443 }
        }
        _ => host.clone(),
    }
}

/// Two new keys for each place of admission of the ts hosts of `hosts`,
/// each admitted there for `ADMIT_TTL_S`.
pub async fn admit_all(web: &Web, hosts: &[Host]) -> Vec<Admitted> {
    let mut all: Vec<Admitted> = Vec::new();
    for host in hosts.iter().filter(|h| h.relay == Relay::Ts) {
        let at = place(host);
        if all.iter().any(|a| a.place == at.authority()) {
            continue;
        }
        all.push(admit(web, &at).await);
    }
    all
}

async fn admit(web: &Web, at: &Host) -> Admitted {
    let place = at.authority();
    let pair = (pod_derp::Secret::random(&mut OsEntropy), pod_derp::Secret::random(&mut OsEntropy));
    let (Ok(a), Ok(b)) = pair else {
        let admit = Admit::Failed("the system gave no random bytes for a key".into());
        return Admitted { place, keys: None, at: Instant::now(), admit };
    };
    let keys = [Arc::new(a), Arc::new(b)];
    let mut admit_now = Admit::Yes;
    for key in &keys {
        admit_now = admit_key(web, at, &format!("nodekey:{}", key.public().hex())).await;
        if admit_now != Admit::Yes {
            break;
        }
    }
    Admitted { place, keys: Some(keys), at: Instant::now(), admit: admit_now }
}

/// Admit the node key `key` (`nodekey:HEX`) at the place `at` for
/// [`ADMIT_TTL_S`].
pub async fn admit_key(web: &Web, at: &Host, key: &str) -> Admit {
    let path = format!("{}?ttl={ADMIT_TTL_S}", ts::path::ADMIT);
    match web.post_text(at, &path, key.to_string()).await {
        Ok(answer) if answer.status == 200 => Admit::Yes,
        Ok(answer) if matches!(answer.status, 404 | 405) => Admit::Absent(answered("POST", &path, &answer)),
        Ok(answer) => Admit::Failed(answered("POST", &path, &answer)),
        Err(why) => Admit::Failed(why),
    }
}

/// Why a login or an exchange failed.
enum Missed {
    /// The host refused the key: `1008 not authorized`.
    NotAdmitted(String),
    Other(String),
}

impl From<String> for Missed {
    fn from(why: String) -> Missed {
        Missed::Other(why)
    }
}

/// The row of the DERP exchange of `host`, with the keys of its place.
pub async fn exchange(web: &Web, host: &Host, admitted: &[Admitted]) -> Row {
    const CASE: &str = "DERP exchange";
    let at = place(host).authority();
    let Some(keys) = admitted.iter().find(|a| a.place == at) else {
        return row(host, CASE, true, Verdict::Fail(format!("no keys were made for {at}")));
    };
    let Some(pair) = &keys.keys else {
        let why = match &keys.admit {
            Admit::Failed(why) | Admit::Absent(why) => why.clone(),
            Admit::Yes => format!("no keys were made for {at}"),
        };
        return row(host, CASE, true, Verdict::Fail(why));
    };
    let wait = if keys.admit == Admit::Yes { keys.at + ADMIT_WAIT } else { Instant::now() };
    match derp(web, host, pair, wait).await {
        Ok(()) => row(host, CASE, true, Verdict::Pass),
        Err(Missed::Other(why)) => row(host, CASE, true, Verdict::Fail(why)),
        Err(Missed::NotAdmitted(why)) => match &keys.admit {
            Admit::Yes => {
                let waited = ADMIT_WAIT.as_secs();
                let words = format!("{why}, also {waited} s after the admission of the key at {at}");
                row(host, CASE, true, Verdict::Fail(words))
            }
            Admit::Absent(absent) => {
                let words = format!("the host admits known keys alone ({why}), and {at} admits no key: {absent}");
                row(host, CASE, false, Verdict::NotSeen(words))
            }
            Admit::Failed(failed) => {
                let words = format!("{why}; the admission of the key at {at} failed: {failed}");
                row(host, CASE, true, Verdict::Fail(words))
            }
        },
    }
}

/// A DERP connection of `secret` to `host`; `serves` takes links. A refused
/// key logs in again each `AGAIN` until `wait`.
async fn derp_conn(
    web: &Web,
    host: &Host,
    secret: &Arc<pod_derp::Secret>,
    serves: bool,
    wait: Instant,
) -> Result<pod_derp::Conn, Missed> {
    loop {
        match derp_once(web, host, secret, serves).await {
            Err(Missed::NotAdmitted(_)) if Instant::now() + AGAIN < wait => tokio::time::sleep(AGAIN).await,
            done => return done,
        }
    }
}

async fn derp_once(
    web: &Web,
    host: &Host,
    secret: &Arc<pod_derp::Secret>,
    serves: bool,
) -> Result<pod_derp::Conn, Missed> {
    let limit = web.options.limit;
    let (tls, _) = web
        .way
        .open_tls(&host.name, host.port, &host.name, &web.options.trust, limit, &[])
        .await
        .map_err(|e| e.to_string())?;
    let setup = pod_derp::conn::Setup {
        secret: secret.clone(),
        serves,
        events: Arc::new(pod_core::NoEvents),
        names: pod_derp::Names::default(),
    };
    let server = pod_derp::Server::new(&host.name, host.port)?;
    let started = pod_derp::Conn::start(server, Box::new(tls), setup);
    match tokio::time::timeout(limit, started).await {
        Err(_) => Err(Missed::Other("the DERP login did not end in time".into())),
        Ok(Ok(conn)) => Ok(conn),
        Ok(Err(e)) => {
            let words = format!("the DERP login failed: {}", e.chain());
            let refused = e.class == Class::Refused && e.text().contains(pod_derp::server::REFUSED_REASON);
            Err(if refused { Missed::NotAdmitted(words) } else { Missed::Other(words) })
        }
    }
}

/// The two keys log in to DERP at `host`, and a link carries bytes between
/// them.
async fn derp(web: &Web, host: &Host, keys: &[Arc<pod_derp::Secret>; 2], wait: Instant) -> Result<(), Missed> {
    const SAID: &[u8] = b"podrelay conform";
    let node = derp_conn(web, host, &keys[0], true, wait).await?;
    let client = match derp_conn(web, host, &keys[1], false, wait).await {
        Ok(client) => client,
        Err(missed) => {
            node.close();
            return Err(missed);
        }
    };
    let node_key = keys[0].public();
    let limit = web.options.limit;
    let carried = async {
        let mut link = client.open_link(node_key, &mut OsEntropy).map_err(|e| e.chain())?;
        let accepting = async { node.accept().await.ok_or_else(|| "the node took no link".to_string()) };
        let (far, opened) = tokio::join!(accepting, link.opened());
        let mut far = far?;
        opened.map_err(|e| format!("the link did not open: {e}"))?;
        link.write_all(SAID).await.map_err(|e| e.to_string())?;
        let mut got = vec![0u8; SAID.len()];
        far.read_exact(&mut got).await.map_err(|e| e.to_string())?;
        if got != SAID { Err("the bytes changed on the way".to_string()) } else { Ok(()) }
    };
    let result = tokio::time::timeout(limit, carried).await.unwrap_or_else(|_| Err("no bytes came in time".into()));
    node.close();
    client.close();
    result.map_err(Missed::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_of_the_facts_admits_at_its_origin_another_at_itself() {
        let worker = super::super::host("tcp.ts.relay.ajam.dev").unwrap();
        assert_eq!(place(&worker).authority(), "tcp.ts.relay.ajam.dev");
        let middleware = super::super::host("mw-lax-1.ts.relay.ajam.dev").unwrap();
        assert_eq!(
            (place(&middleware).authority(), place(&middleware).kind),
            ("tcp.ts.relay.ajam.dev".into(), Kind::Worker)
        );
        let other = super::super::host("mw-9.ts.example:8443").unwrap();
        assert_eq!(place(&other), other);
    }

    #[test]
    fn the_life_of_an_admission_is_in_the_bounds_of_the_contract() {
        assert!((ts::admit::TTL_MIN_S..=ts::admit::TTL_MAX_S).contains(&ADMIT_TTL_S));
        assert!(ADMIT_WAIT < Duration::from_secs(ADMIT_TTL_S));
    }
}
