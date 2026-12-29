//! The secret headers of one dial, from their sources into memory that is
//! wiped.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use pod_ws::headers::Header;
use serde::Deserialize;
use serde_json::value::RawValue;
use zeroize::Zeroizing;

use crate::Error;
use crate::command::For;
use crate::config::{Command, Config};
use crate::target::Variables;

/// The most bytes of a file of one secret.
const MOST: u64 = 16 * 1024;

/// Each header of `config` for one dial, with its `Origin`.
pub(crate) async fn headers(config: &Config, why: For, variables: &Arc<Variables>) -> Result<Vec<Header>, Error> {
    let mut headers = Vec::new();
    if let Some(origin) = &config.origin {
        headers.push(("Origin", Zeroizing::new(origin.clone())));
    }
    if !config.files.is_empty() {
        let files = config.files.clone();
        // The home of a user can be on a network.
        let read = tokio::task::spawn_blocking(move || files.into_iter().map(of_file).collect::<Result<Vec<_>, _>>());
        headers.extend(read.await.map_err(|_| Error::config("the read of a secret file did not end"))??);
    }
    if let Some(runs) = &config.runs {
        headers.extend(runs.run(why, variables).await?.iter().cloned());
    }
    Ok(headers)
}

/// The value in the file `path`, with no line end.
fn of_file((name, path): (&'static str, PathBuf)) -> Result<Header, Error> {
    let bytes = Zeroizing::new(pod_core::files::read_secret(&path, MOST).map_err(Error::config)?);
    let text = std::str::from_utf8(&bytes).unwrap_or_default().trim();
    if text.is_empty() || text.contains(char::is_control) {
        return Err(Error::config(format!("{} is not one line of text", path.display())));
    }
    Ok((name, Zeroizing::new(text.to_string())))
}

/// The output of the command: `{"headers": {"NAME": "VALUE"}}`.
#[derive(Deserialize)]
struct Output<'a> {
    #[serde(borrow)]
    headers: BTreeMap<String, &'a RawValue>,
}

/// The headers in the output of `command`: each one that the config names, and
/// no other. An error has no part of the output.
pub(crate) fn of_output(command: &Command, out: &[u8]) -> Result<Vec<Header>, Error> {
    let bad = |why: &str| Error::config(format!("the output of the command {why}"));
    let form = "is not {\"headers\": {\"NAME\": \"VALUE\"}}";
    let output: Output = serde_json::from_slice(out).map_err(|_| bad(form))?;
    if output.headers.len() != command.headers.len() {
        return Err(bad("has other headers than the config names"));
    }
    let of = |name: &&'static str| {
        let found = output.headers.iter().find(|(given, _)| given.eq_ignore_ascii_case(name));
        let (_, raw) = found.ok_or_else(|| bad(&format!("has no header {name}")))?;
        let value = text_of(raw.get()).ok_or_else(|| bad(&format!("has no text for the header {name}")))?;
        Ok((*name, value))
    };
    command.headers.iter().map(of).collect()
}

/// The text of the JSON string `raw`. serde_json keeps a copy of a string with
/// an escape in memory that is not wiped.
fn text_of(raw: &str) -> Option<Zeroizing<String>> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    // Never longer than its form in JSON, so it never moves.
    let mut text = Zeroizing::new(String::with_capacity(inner.len()));
    let mut rest = inner.chars();
    while let Some(c) = rest.next() {
        let c = match c {
            '\\' => match rest.next()? {
                c @ ('"' | '\\' | '/') => c,
                'u' => {
                    let digits: Option<u32> = (0..4).try_fold(0, |n, _| Some(n * 16 + rest.next()?.to_digit(16)?));
                    char::from_u32(digits?)?
                }
                // A control character is not part of a header.
                _ => return None,
            },
            c => c,
        };
        text.push(c);
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
#[path = "secret_tests.rs"]
mod tests;
