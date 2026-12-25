//! A named target: a fixed address, or the owner file that names the port
//! and its process, and the dial of one connection.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use tokio::net::TcpStream;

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

    /// A connection to the target within `limit`, after the check of its
    /// owner where it has one.
    pub(crate) async fn dial(&self, limit: Duration) -> Result<TcpStream, Code> {
        let at = match &self.to {
            To::Address(at) => *at,
            To::OwnerFile(file) => {
                let file = file.clone();
                // Reads of files: not on a thread that carries connections.
                let checked = tokio::task::spawn_blocking(move || Owner::read(&file)?.check()).await;
                checked.map_err(|_| Code::OwnerUnreadable)??
            }
        };
        let tcp = match tokio::time::timeout(limit, TcpStream::connect(at)).await {
            Ok(Ok(tcp)) => tcp,
            Ok(Err(_)) | Err(_) => return Err(Code::Refused),
        };
        // A key press must not wait for the acknowledgement of the one before.
        let _ = tcp.set_nodelay(true);
        Ok(tcp)
    }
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
    use super::*;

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
