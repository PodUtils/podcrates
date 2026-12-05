//! The node's call of a sliding renewal (`crate::sliding`; GitHub #277,
//! PodUtils/podnet#358): `POST /v1/pair/<name>/renew` with the node token.
//! The answer gives the pair's new end and a new node token; the caller
//! keeps the renewed pair at once, as the relay refuses the old node token
//! after the first use of the new one. A relay that has no such path answers
//! 404 or 405, which is no refusal: it renews no pair.

use zeroize::Zeroizing;

use super::{Pair, PairContext, PairError, checked, refused};
use crate::sliding::{self, Answer, Ask, Expect};

/// What a sliding renewal gave.
#[derive(Debug)]
pub enum Slid {
    /// The renewed pair, and the leg leases of the answer.
    Renewed(Pair, Vec<Zeroizing<String>>),
    /// The relay renews no pair: 404 or 405 at the path.
    NotServed,
}

/// Renew `pair` by its node token, asking for `legs` leg leases.
pub async fn slide(ctx: &PairContext<'_>, pair: &Pair, legs: u8) -> Result<Slid, PairError> {
    let name = checked(&pair.name)?;
    let path = sliding::path(name).ok_or(PairError::BadAnswer("the name could change the relay path"))?;
    let ask = Ask { legs: legs.min(sliding::MAX_LEGS) };
    let response = pod_ws::client::https_with_token(
        &ctx.ctx.way,
        "POST",
        &ctx.relay.host,
        ctx.relay.port,
        &path,
        ask.body().as_bytes(),
        pair.node_token(),
        64 * 1024,
        ctx.trust,
        ctx.timeout,
    )
    .await
    .map_err(PairError::Connect)?;
    match response.status {
        200..=299 => {
            let expect = Expect {
                name,
                host: &ctx.relay.host,
                expires_ms: u64::try_from(pair.expires_ms).unwrap_or(0),
                legs: ask.legs,
            };
            let answer = Answer::read(&response.body, &expect).map_err(|e| PairError::BadAnswer(e.name()))?;
            let leases = answer.leg_leases().map(|l| Zeroizing::new(l.to_string())).collect();
            Ok(Slid::Renewed(pair.renewed(&answer), leases))
        }
        404 | 405 => Ok(Slid::NotServed),
        status => Err(refused(status, &response)),
    }
}

impl Pair {
    /// This pair with the new node token and the new end of `answer`; the
    /// connect token and the stop token stay.
    pub fn renewed(&self, answer: &Answer) -> Pair {
        Pair {
            relay: self.relay.clone(),
            name: self.name.clone(),
            node_token: Zeroizing::new(answer.node_token().to_string()),
            connect_token: self.connect_token.clone(),
            stop_token: self.stop_token.clone(),
            expires_ms: i64::try_from(answer.expires_ms).unwrap_or(i64::MAX),
            once: self.once,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A renewed copy takes the new node token and end, and keeps the
    /// connect token and the stop token.
    #[test]
    fn a_renewed_copy_takes_the_new_node_token() {
        let (name, token) = (format!("p-{}", "0".repeat(32)), "a".repeat(64));
        let body = format!(
            r#"{{"name":"{name}","node_token":"{token}","connect_token":"{token}","stop_token":"{token}","expires":3600000}}"#
        );
        let relay = crate::relay::Relay { host: "relay.test".into(), port: 443 };
        let pair = super::super::parse(&relay, body.as_bytes(), 0).unwrap();
        let answer = Answer::new(&name, Zeroizing::new("b".repeat(43)), 7_200_000, Vec::new());
        let renewed = pair.renewed(&answer);
        assert_eq!((renewed.node_token(), renewed.expires_ms), ("b".repeat(43).as_str(), 7_200_000));
        assert_eq!((renewed.connect_token(), renewed.stop_token()), (pair.connect_token(), pair.stop_token()));
        assert_eq!(renewed.name, pair.name);
    }
}
