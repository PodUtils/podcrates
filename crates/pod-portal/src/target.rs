//! A named target: a fixed address, or the owner file that names the port
//! and its process, and the dial of one connection.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};

use crate::code::Code;
use crate::owner::Owner;

/// Where the connections of a target go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    /// This address.
    Address(SocketAddr),
    /// The port of the process that this file names, read for each
    /// connection.
    OwnerFile(PathBuf),
}

/// One target of the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub to: To,
}

impl Target {
    /// `NAME=ADDR:PORT` or `NAME=@FILE`. An address off the loopback is
    /// refused unless `remote`.
    pub fn parse(text: &str, remote: bool) -> Result<Target, String> {
        let (name, to) = text.split_once('=').ok_or_else(|| format!("{text:?} is not NAME=ADDR:PORT or NAME=@FILE"))?;
        pod_core::names::check_named(name, "the name of a target")?;
        let to = match to.strip_prefix('@') {
            Some("") => return Err(format!("the target {name} names no file after @")),
            Some(file) => To::OwnerFile(PathBuf::from(file)),
            None => To::Address(address(name, to, remote)?),
        };
        Ok(Target { name: name.to_string(), to })
    }

    /// The word of the status for the kind of the target.
    pub fn kind(&self) -> &'static str {
        match self.to {
            To::Address(_) => "address",
            To::OwnerFile(_) => "owner_file",
        }
    }

    /// [`To::dial`] of the target.
    pub(crate) async fn dial(&self, limit: Duration) -> Result<TcpStream, Code> {
        self.to.dial(limit).await
    }
}

impl To {
    /// A connection to the target, with the checks of its owner where it has
    /// one, before the connect and after it: all of it within `limit`. The owner
    /// file is read again each time. So a node of a relay can check its target
    /// as this server does.
    pub async fn dial(&self, limit: Duration) -> Result<TcpStream, Code> {
        let deadline = Instant::now() + limit;
        let tcp = match self {
            To::Address(at) => connect(*at, deadline).await?,
            To::OwnerFile(file) => {
                let file = file.clone();
                let check = move || -> Result<Found, Code> {
                    let owner = Owner::read(&file)?;
                    let (at, inode) = owner.listener()?;
                    Ok((owner, at, inode))
                };
                checked(check, deadline).await?
            }
        };
        // A key press must not wait for the acknowledgement of the one before.
        let _ = tcp.set_nodelay(true);
        Ok(tcp)
    }
}

async fn connect(at: SocketAddr, deadline: Instant) -> Result<TcpStream, Code> {
    match timeout_at(deadline, TcpStream::connect(at)).await {
        Ok(Ok(tcp)) => Ok(tcp),
        Ok(Err(_)) | Err(_) => Err(Code::Refused),
    }
}

/// What a check finds: the owner, its address, and the inode of its listener.
type Found = (Owner, SocketAddr, u64);

/// A connection to the address that `check` gives, which must find the same
/// again after the connect: between a check and a connect the process can end or
/// close its listener, and another one can take its port. The same inode is the
/// socket that the process held at both checks. No byte goes before the second
/// check.
async fn checked<C>(check: C, deadline: Instant) -> Result<TcpStream, Code>
where
    C: Fn() -> Result<Found, Code> + Send + Sync + 'static,
{
    let check = Arc::new(check);
    let run = || {
        let check = check.clone();
        // Reads of files: not on a thread that carries connections.
        let ran = tokio::task::spawn_blocking(move || check());
        async move {
            match timeout_at(deadline, ran).await {
                Ok(Ok(found)) => found,
                Ok(Err(_)) | Err(_) => Err(Code::OwnerUnreadable),
            }
        }
    };
    let before = run().await?;
    let tcp = connect(before.1, deadline).await?;
    if run().await? == before { Ok(tcp) } else { Err(Code::OwnerChanged) }
}

fn address(name: &str, text: &str, remote: bool) -> Result<SocketAddr, String> {
    let at: SocketAddr = text.parse().map_err(|_| format!("the target {name} has no numeric address: {text:?}"))?;
    if at.port() == 0 {
        return Err(format!("the target {name} has the port 0"));
    }
    if !remote && !at.ip().to_canonical().is_loopback() {
        return Err(format!("the target {name} is not on the loopback; give --allow-remote-target to permit it"));
    }
    Ok(at)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::io::AsyncReadExt as _;
    use tokio::net::TcpListener;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(20);

    fn owner(pid: u32) -> Owner {
        Owner {
            port: 2022,
            by: crate::owner::By::Process { pid, start: "777".into() },
            proof: crate::owner::Proof::default(),
        }
    }

    /// The owner changes between the check and the connect: the connection
    /// ends with its code, and the target gets no byte.
    #[tokio::test]
    async fn the_owner_is_checked_again_after_the_connect() {
        pod_testkit::need_loopback!();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        for (second, want) in [
            (Ok((owner(1), at, 11)), None),
            (Err(Code::ForeignListener), Some(Code::ForeignListener)),
            (Ok((owner(2), at, 11)), Some(Code::OwnerChanged)),
            // The owner closed its listener and opened another one.
            (Ok((owner(1), at, 12)), Some(Code::OwnerChanged)),
        ] {
            let asked = Arc::new(AtomicUsize::new(0));
            let count = asked.clone();
            let check = move || match count.fetch_add(1, Ordering::SeqCst) {
                0 => Ok((owner(1), at, 11)),
                _ => second.clone(),
            };
            let got = checked(check, Instant::now() + LIMIT).await;
            assert_eq!(asked.load(Ordering::SeqCst), 2);
            assert_eq!(got.as_ref().err(), want.as_ref());
            drop(got);
            let (mut far, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let read = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), far.read_to_end(&mut bytes));
            read.await.expect("the end of the connection").unwrap();
            assert!(bytes.is_empty(), "{bytes:?}");
        }
    }

    /// A check that hangs, as on a file system that does not answer, ends
    /// with the time of the dial.
    #[tokio::test]
    async fn a_check_that_hangs_ends_with_the_time_of_the_dial() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let check = move || {
            let _ = held.lock().unwrap().recv();
            Err(Code::NoListener)
        };
        let dial = checked(check, Instant::now() + Duration::from_millis(100));
        let got = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), dial).await.expect("in time");
        assert_eq!(got.err(), Some(Code::OwnerUnreadable));
        drop(release);
    }

    #[test]
    fn a_target_is_a_name_with_an_address_or_a_file() {
        let vm = Target::parse("vm=127.0.0.1:2022", false).unwrap();
        assert_eq!((vm.name.as_str(), vm.kind()), ("vm", "address"));
        assert_eq!(vm.to, To::Address("127.0.0.1:2022".parse().unwrap()));
        assert!(Target::parse("vm=[::1]:2022", false).is_ok());
        let host = Target::parse("host=@/run/a=b.json", false).unwrap();
        assert_eq!((host.kind(), host.to), ("owner_file", To::OwnerFile("/run/a=b.json".into())));
        for bad in [
            "vm",
            "=127.0.0.1:1",
            "Vm=127.0.0.1:1",
            "a/b=127.0.0.1:1",
            "vm=",
            "vm=@",
            "vm=localhost:1",
            "vm=127.0.0.1:0",
        ] {
            assert!(Target::parse(bad, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_address_off_the_loopback_needs_a_word_of_the_user() {
        for far in ["vm=0.0.0.0:22", "vm=192.0.2.1:22", "vm=[2001:db8::1]:22"] {
            assert!(Target::parse(far, false).unwrap_err().contains("--allow-remote-target"), "{far}");
            assert!(Target::parse(far, true).is_ok(), "{far}");
        }
    }
}
