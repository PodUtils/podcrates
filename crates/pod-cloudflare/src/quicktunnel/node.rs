//! Request a node's tunnel for the duration of its provisioning budget.

use super::{AuthMode, Host, ProvisionError, QuickTunnel, request_once};
use pod_core::{Class, Event, Failure, Stage};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Provision a public name. Retry a temporary refusal or replace a nested name.
pub async fn provision_node(host: &Host, endpoint: &str, user_agent: &str) -> Result<QuickTunnel, Failure> {
    let budget = host.settings.provision_budget;
    let start = tokio::time::Instant::now();
    let mut names = 0;
    let mut attempt = 0u32;
    loop {
        attempt = attempt.saturating_add(1);
        let result = request_once(host, endpoint, AuthMode::Public, user_agent, Duration::from_secs(15), None).await;
        let err = match result {
            Ok(tunnel) => {
                if super::retry_name(&tunnel.hostname, &mut names, start.elapsed() < budget)? {
                    continue;
                }
                return Ok(tunnel);
            }
            Err(err) => err,
        };
        let service = endpoint
            .split_once("://")
            .map_or(endpoint, |(_, rest)| rest)
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        let ProvisionError::Status { code, body, retry_after } = &err else {
            return Err(match &err {
                ProvisionError::Service(errors) => {
                    let why =
                        errors.iter().map(|e| format!("[{}] {}", e.code, e.message)).collect::<Vec<_>>().join("; ");
                    let detail: String = pod_core::text::one_line(&why).chars().take(200).collect();
                    Failure::said(
                        Stage::EdgeRegister,
                        Class::Unavailable,
                        format!("{service} made no tunnel: {detail}"),
                        err,
                    )
                }
                ProvisionError::Decode(_) => Failure::new(
                    Stage::EdgeRegister,
                    Class::Protocol,
                    format!("{service} gave a reply that is not a tunnel: not the expected JSON"),
                ),
                _ => err.into(),
            });
        };
        let detail: String = body.chars().take(200).collect();
        let mut line = format!("{service} answered {code}");
        if !detail.is_empty() {
            line.push_str(": ");
            line.push_str(&detail);
        }
        if *code != 429 && !(500..600).contains(code) {
            return Err(Failure::said(Stage::EdgeRegister, Class::Refused, line, err));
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
}
