//! The checks of the path of an upgrade: no secret goes in it.

/// The checks of [`super::WsClientConfig::validate`] on a path of the relay and the
/// name that its certificate must carry.
pub fn check_path(path: &str, server_name: &str) -> Result<(), String> {
    if let Some((_, query)) = path.split_once('?')
        && !relay_knobs_only(query)
    {
        return Err("the WebSocket path carries a query string other than the relay's connect \
             knobs; the token belongs in the X-Relay-Token header, and a query string \
             ends up in proxy access logs"
            .to_string());
    }
    if !path.starts_with('/') {
        return Err(format!("the WebSocket path must begin with '/': {path:?}"));
    }
    if path.contains(['\r', '\n', ' ']) {
        return Err("the WebSocket path contains whitespace".into());
    }
    if server_name.is_empty() {
        return Err("a server name is required: hostname verification has no bypass".into());
    }
    Ok(())
}

/// Whether `query` holds only the relay's documented connect knobs
/// (`family=4|6`, `dial=lazy`, `path=vpc|direct`, `precheck=<ms>`,
/// `end=frame`, `taken=frame`, and a node's `replace=1`), none of which can
/// carry a secret.
pub fn relay_knobs_only(query: &str) -> bool {
    !query.is_empty()
        && query.split('&').all(|pair| match pair.split_once('=') {
            Some(("family", v)) => v == "4" || v == "6",
            Some(("dial", v)) => v == "lazy",
            Some(("path", v)) => v == "vpc" || v == "direct",
            Some(("end" | "taken", v)) => v == "frame",
            Some(("replace", v)) => v == "1",
            Some(("precheck", v)) => !v.is_empty() && v.len() <= 7 && v.bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        })
}
