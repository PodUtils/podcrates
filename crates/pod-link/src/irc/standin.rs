//! A stand-in of an IRC server on the loopback (feature `irc-standin`),
//! for the tests of this crate and of a consumer. It takes `NICK` and
//! `USER` (and gives `001`), `JOIN` (and gives the echo and `366`), `PING`
//! and `PONG`, `QUIT`, and relays each `PRIVMSG` to a channel to the other
//! members of the channel with the prefix of its sender. It sends a `PING`
//! first, so that each client shows its `PONG`.
//!
//! As a server, it refuses a line of more than 512 bytes with `ERROR` and
//! closes: a client that makes a longer line fails against it. It keeps no
//! limit on the lines that wait for a slow client.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

use super::lines::Lines;
use super::wire::{self, LINE_MAX};

/// The members of each channel: the id of a client and its queue of lines.
type Channels = Arc<Mutex<HashMap<String, Vec<(u64, UnboundedSender<String>)>>>>;

/// A running stand-in. A drop stops it.
pub struct Standin {
    addr: SocketAddr,
    task: JoinHandle<()>,
    pongs: Arc<AtomicU64>,
}

impl Standin {
    /// Start a stand-in on an ephemeral port of 127.0.0.1.
    pub async fn start() -> io::Result<Standin> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let channels: Channels = Arc::default();
        let pongs = Arc::new(AtomicU64::new(0));
        let counted = pongs.clone();
        let task = tokio::spawn(async move {
            let mut next = 0u64;
            while let Ok((socket, _)) = listener.accept().await {
                next += 1;
                tokio::spawn(client(socket, next, channels.clone(), counted.clone()));
            }
        });
        Ok(Standin { addr, task, pongs })
    }

    /// The address of the stand-in.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The `PONG` lines that the clients sent.
    pub fn pongs(&self) -> u64 {
        self.pongs.load(Ordering::SeqCst)
    }
}

impl Drop for Standin {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The session of one client.
async fn client(socket: TcpStream, id: u64, channels: Channels, pongs: Arc<AtomicU64>) {
    let (read, mut write) = socket.into_split();
    let (out, mut queue) = unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(line) = queue.recv().await {
            if write.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
        let _ = write.shutdown().await;
    });
    let _ = out.send("PING :standin\r\n".into());
    let mut lines = Lines::new(read, LINE_MAX);
    let (mut nick, mut user) = (None::<String>, false);
    let mut joined = Vec::new();
    loop {
        let text = match lines.next().await {
            Ok(Some(text)) => text,
            Ok(None) => break,
            Err(e) => {
                let _ = out.send(format!("ERROR :{e}\r\n"));
                break;
            }
        };
        let Some(line) = wire::parse(&text) else { continue };
        let first = line.params.first().cloned().unwrap_or_default();
        match line.command.as_str() {
            "NICK" => nick = Some(first),
            "USER" => user = true,
            "PONG" => {
                pongs.fetch_add(1, Ordering::SeqCst);
            }
            "PING" => {
                let _ = out.send(format!(":standin PONG standin :{first}\r\n"));
            }
            "QUIT" => break,
            "JOIN" => {
                let Some(nick) = nick.as_deref().filter(|_| user) else {
                    let _ = out.send(":standin 451 * :You have not registered\r\n".into());
                    continue;
                };
                channels
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(first.clone())
                    .or_default()
                    .push((id, out.clone()));
                joined.push(first.clone());
                let _ = out
                    .send(format!(":{nick}!u@standin JOIN {first}\r\n:standin 366 {nick} {first} :End of NAMES\r\n"));
            }
            "PRIVMSG" if joined.contains(&first) => {
                let nick = nick.as_deref().unwrap_or("*");
                let relayed = format!(":{nick}!u@standin {text}\r\n");
                let members = channels.lock().unwrap_or_else(|e| e.into_inner());
                for (member, queue) in members.get(&first).into_iter().flatten() {
                    if *member != id {
                        let _ = queue.send(relayed.clone());
                    }
                }
            }
            _ => {}
        }
        if line.command == "USER"
            && let Some(nick) = nick.as_deref()
        {
            let _ = out.send(format!(":standin 001 {nick} :Welcome to the stand-in\r\n"));
        }
    }
    {
        let mut members = channels.lock().unwrap_or_else(|e| e.into_inner());
        for channel in &joined {
            if let Some(list) = members.get_mut(channel) {
                list.retain(|(member, _)| *member != id);
            }
        }
    }
    drop(out);
    let _ = writer.await;
}
