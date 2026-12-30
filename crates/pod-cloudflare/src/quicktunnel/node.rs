//! Request a node's tunnel for the duration of its provisioning budget.

use super::{AuthMode, Host, ProvisionError, QuickTunnel, request_once};
use pod_core::{Class, Event, Failure, Stage};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Provision a public name. Only a service refusal can start another request.
pub async fn provision_node(host: &Host, endpoint: &str, user_agent: &str) -> Result<QuickTunnel, Failure> {
    let budget = host.settings.provision_budget;
    let start = tokio::time::Instant::now();
    for attempt in 1u32.. {
        let result = request_once(host, endpoint, AuthMode::Public, user_agent, Duration::from_secs(15), None).await;
        let err = match result {
            Ok(tunnel) => return Ok(tunnel),
            Err(err) => err,
        };
        let ProvisionError::Status { code, body, retry_after } = &err else { return Err(err.into()) };
        if *code != 429 && !(500..600).contains(code) {
            return Err(err.into());
        }
        let service = endpoint.trim_end_matches('/').split_once("://").map_or(endpoint, |(_, host)| host);
        let detail: String = body.chars().take(200).collect();
        let mut line = format!("{service} answered {code}");
        if !detail.is_empty() {
            line.push_str(": ");
            line.push_str(&detail);
        }
        let left = budget.saturating_sub(start.elapsed());
        if let Some(wait) = retry_after.filter(|wait| *wait > left) {
            let secs = wait.as_secs();
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
            let until = pod_core::clock::http_date(now.saturating_add(secs).min(i64::MAX as u64) as i64);
            line.push_str(&format!(
                "; it asks to wait {secs} s, until {until}, past the {} s that {} asks again for: run again then",
                budget.as_secs(),
                host.settings.words.name
            ));
        } else if left.is_zero() {
            line.push_str(&format!("; still refused after {} s of requests: run again later", budget.as_secs()));
        } else {
            let wait = retry_after
                .unwrap_or_else(|| pod_core::backoff::backoff(attempt).min(left))
                .max(Duration::from_secs(1));
            line.push_str(&format!("; asking again in {} s", wait.as_secs()));
            host.event(Event::warn("quick.provision", line));
            tokio::time::sleep(wait).await;
            continue;
        }
        return Err(Failure::said(Stage::EdgeRegister, Class::TempFail, line, err));
    }
    unreachable!("at least one second elapses between two attempts")
}
