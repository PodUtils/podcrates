//! The refusal of a node whose pair its owner stopped.

use std::net::IpAddr;

use pod_relay_core::contract::ssh::reverse::PAIR_STOPPED;
use pod_relay_core::ssh::said::Of;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::ssh::request::answer;
use crate::ssh::{Ssh, now_ms};

/// Answer `403` with [`PAIR_STOPPED`] when `token` is the node token of the pair
/// `name`, which its owner stopped: that node ends in place of a new try. With
/// each other token this answers nothing and gives `false`, so that the caller
/// refuses it as each failed authentication. The line names the pair, as the
/// token proved it.
pub(super) async fn stopped<S>(stream: &mut S, ssh: &Ssh, name: &str, token: Option<&str>, from: Option<IpAddr>) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if !ssh.pairs.was_stopped(name, token, now_ms()) {
        return false;
    }
    answer(stream, ssh.refused(&Of::client(from).with_pair(name), 403, PAIR_STOPPED, None)).await;
    true
}
