//! The UDP route from the test stack to the loopback.

use std::collections::{HashMap, hash_map::Entry};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

/// The tasks of a UDP route, aborted with it.
#[derive(Default)]
struct Readers(Vec<AbortHandle>);

impl Drop for Readers {
    fn drop(&mut self) {
        for reader in &self.0 {
            reader.abort();
        }
    }
}

/// Carry each datagram to the port of `inside` to `outside`, from a socket
/// of the loopback for each sender, and each answer back from the address
/// that the sender asked.
pub(super) async fn udp_route(mut inside: pod_netstack::UdpSocket, outside: SocketAddr) {
    let (answers, mut back) = mpsc::channel::<(Vec<u8>, SocketAddr, IpAddr)>(256);
    let mut out: HashMap<(SocketAddr, IpAddr), Arc<tokio::net::UdpSocket>> = HashMap::new();
    let mut readers = Readers::default();
    let mut buf = vec![0u8; 2048];
    loop {
        tokio::select! {
            got = inside.recv_from_to(&mut buf) => {
                let Ok((n, from, to)) = got else { return };
                let key = (from, to.ip());
                if let Entry::Vacant(slot) = out.entry(key) {
                    let Ok(socket) = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await else { continue };
                    if socket.connect(outside).await.is_err() {
                        continue;
                    }
                    let socket = Arc::new(socket);
                    let (reader, answers) = (socket.clone(), answers.clone());
                    let task = tokio::spawn(async move {
                        let mut buf = vec![0u8; 2048];
                        while let Ok(n) = reader.recv(&mut buf).await {
                            if answers.send((buf[..n].to_vec(), key.0, key.1)).await.is_err() {
                                return;
                            }
                        }
                    });
                    readers.0.push(task.abort_handle());
                    slot.insert(socket);
                }
                let _ = out[&key].send(&buf[..n]).await;
            }
            Some((data, to, source)) = back.recv() => {
                let _ = inside.send_to_from(&data, to, source).await;
            }
        }
    }
}
