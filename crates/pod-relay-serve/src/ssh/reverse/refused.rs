//! The refusal of a node whose pair its owner stopped, and the answer of a stop.

use std::net::IpAddr;

use pod_relay_core::contract::ssh::reverse::PAIR_STOPPED;
use pod_relay_core::ssh::said::Of;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::ssh::mint::json_answer;
use crate::ssh::request::{answer, refusal};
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

/// Answer a stop whose token was checked: whether a node was joined and the
/// sessions that ended, or a `503` for an end that the file did not take. The
/// same stop then writes it again.
pub(super) async fn told_stop<S>(stream: &mut S, ssh: &Ssh, of: &Of, done: Result<(bool, usize), String>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let reply = match done {
        Ok((stopped, sessions)) => {
            ssh.event_of(of, "reverse stop");
            json_answer(&json!({ "stopped": stopped, "sessions": sessions }))
        }
        Err(why) => {
            ssh.event_of(of, &format!("reverse stop, and not written: {why}"));
            let why = format!("/v1/stop: the pair ended, and a restart can bring it back: {why}; ask again");
            refusal(503, &why, &[("Retry-After", "5")])
        }
    };
    answer(stream, reply).await
}
