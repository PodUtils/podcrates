//! A stand-in of a Syncthing relay on the loopback (feature
//! `syncthing-standin`), for the tests of this crate and of a consumer.
//! As the relay of Syncthing, it reads the first byte of each connection:
//! a TLS handshake (0x16) is a protocol connection, each other byte starts
//! a session connection.
//!
//! * A protocol connection presents the certificate of the stand-in and
//!   takes a client whose key the caller named (the TLS of `pod-tls` for
//!   pinned Ed25519 keys); the device ID of the client is the one of its
//!   certificate.
//! * `JoinRelayRequest` (with the token of the stand-in, when it has one)
//!   makes the device wait; `ConnectRequest` to a device that waits gives a
//!   `SessionInvitation` to both, with one random key and no address (the
//!   address of the relay).
//! * A session connection sends the key of an invitation; the stand-in
//!   joins the two connections of one key.

use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use pod_core::entropy::{Entropy, OsEntropy};
use pod_identity::{Identity, KeyName};
use rustls::crypto::CryptoProvider;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

use super::wire::{self, Message, code};
use super::{DeviceId, pin};

/// What the connections of the stand-in share.
#[derive(Default)]
struct Shared {
    /// The devices that wait, and the queue of each.
    waiting: HashMap<DeviceId, UnboundedSender<Message>>,
    /// The keys of the invitations that no end joined yet.
    keys: HashSet<Vec<u8>>,
    /// The first session connection of each key.
    first: HashMap<Vec<u8>, TcpStream>,
}

type State = Arc<Mutex<Shared>>;

fn lock(state: &State) -> std::sync::MutexGuard<'_, Shared> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// A running stand-in. A drop stops it.
pub struct Standin {
    addr: SocketAddr,
    device: DeviceId,
    task: JoinHandle<()>,
}

impl Standin {
    /// Start a stand-in on an ephemeral port of 127.0.0.1 that takes the
    /// clients of `clients`, and with `token` (empty: none).
    pub async fn start(
        provider: Arc<CryptoProvider>,
        clients: impl IntoIterator<Item = KeyName>,
        token: &str,
    ) -> io::Result<Standin> {
        let mut seed = [0u8; 32];
        OsEntropy.fill(&mut seed).map_err(|e| io::Error::other(e.to_string()))?;
        let identity = Arc::new(Identity::from_seed(&seed));
        let device = pin::device_of(&identity);
        let keys = pod_tls::peer::Keys::new(clients);
        let config = pod_tls::peer::server_config(provider, identity, keys, &[pin::ALPN])
            .map_err(|e| io::Error::other(e.to_string()))?;
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let (state, token) = (State::default(), token.to_string());
        let task = tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let (acceptor, state, token) = (acceptor.clone(), state.clone(), token.clone());
                tokio::spawn(async move {
                    let mut first = [0u8; 1];
                    if matches!(socket.peek(&mut first).await, Ok(1)) && first[0] == 0x16 {
                        if let Ok(tls) = acceptor.accept(socket).await {
                            let _ = protocol(tls, &state, &token).await;
                        }
                    } else {
                        let _ = session(socket, &state).await;
                    }
                });
            }
        });
        Ok(Standin { addr, device, task })
    }

    /// The address of the stand-in.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The device ID of the stand-in.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The address of the carrier to listen on the stand-in.
    pub fn address(&self) -> String {
        format!("relay://{}/?id={}", self.addr, self.device)
    }
}

impl Drop for Standin {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn response(code: i32, message: &str) -> Message {
    Message::Response { code, message: message.into() }
}

/// One protocol connection.
async fn protocol(mut tls: tokio_rustls::server::TlsStream<TcpStream>, state: &State, token: &str) -> io::Result<()> {
    let leaf = tls.get_ref().1.peer_certificates().and_then(|c| c.first()).map(|c| c.as_ref().to_vec());
    let device = DeviceId::of_certificate(&leaf.ok_or_else(|| io::Error::other("no client certificate"))?);
    match wire::read(&mut tls).await? {
        Message::JoinRelayRequest { token: given } if given != token => {
            wire::write(&mut tls, &response(code::WRONG_TOKEN, "wrong token")).await
        }
        Message::JoinRelayRequest { .. } => {
            // One queue for the invitations and the pongs: one task writes.
            let (queue, mut outgoing) = unbounded_channel();
            lock(state).waiting.insert(device, queue.clone());
            wire::write(&mut tls, &response(code::SUCCESS, "success")).await?;
            let (mut read, mut write) = tokio::io::split(tls);
            let reader = async {
                while let Ok(Message::Ping) = wire::read(&mut read).await {
                    let _ = queue.send(Message::Pong);
                }
            };
            let writer = async {
                while let Some(message) = outgoing.recv().await {
                    if wire::write(&mut write, &message).await.is_err() {
                        break;
                    }
                }
            };
            tokio::select! {
                () = reader => {}
                () = writer => {}
            }
            lock(state).waiting.remove(&device);
            Ok(())
        }
        Message::ConnectRequest { id } => {
            let target = DeviceId::from_bytes(&id).ok();
            let queue = target.and_then(|t| lock(state).waiting.get(&t).cloned());
            let (Some(target), Some(queue)) = (target, queue) else {
                return wire::write(&mut tls, &response(code::NOT_FOUND, "not found")).await;
            };
            let mut key = vec![0u8; 32];
            OsEntropy.fill(&mut key).map_err(|e| io::Error::other(e.to_string()))?;
            lock(state).keys.insert(key.clone());
            let port = tls.get_ref().0.local_addr()?.port();
            let invite = |from: DeviceId, server_socket| Message::SessionInvitation {
                from: from.as_bytes().to_vec(),
                key: key.clone(),
                address: Vec::new(),
                port,
                server_socket,
            };
            let _ = queue.send(invite(device, true));
            wire::write(&mut tls, &invite(target, false)).await
        }
        _ => wire::write(&mut tls, &response(code::UNEXPECTED_MESSAGE, "unexpected message")).await,
    }
}

/// One session connection: the join with a key, then the bytes of the two
/// ends.
async fn session(mut socket: TcpStream, state: &State) -> io::Result<()> {
    let Message::JoinSessionRequest { key } = wire::read(&mut socket).await? else {
        return wire::write(&mut socket, &response(code::UNEXPECTED_MESSAGE, "unexpected message")).await;
    };
    if !lock(state).keys.contains(&key) {
        return wire::write(&mut socket, &response(code::NOT_FOUND, "not found")).await;
    }
    wire::write(&mut socket, &response(code::SUCCESS, "success")).await?;
    let other = {
        let mut shared = lock(state);
        match shared.first.remove(&key) {
            Some(other) => {
                shared.keys.remove(&key);
                other
            }
            None => {
                shared.first.insert(key, socket);
                return Ok(());
            }
        }
    };
    let mut other = other;
    tokio::io::copy_bidirectional(&mut socket, &mut other).await.map(drop)
}
