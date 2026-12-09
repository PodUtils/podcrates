//! The bytes of a record: a JSON object, its bounds, its refusals.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    Exit, MAX_ENV, MAX_NAME, MAX_PATH, MAX_REPLAY, MAX_SOCKET, MAX_VAR_NAME, MAX_VAR_VALUE, Record, Refused, VERSION,
    hex,
};

/// The most bytes of a file: the bounds of the fields, with room for the
/// hexadecimal replay and the quotes.
pub const MAX_FILE: u64 =
    (2 * MAX_REPLAY + MAX_ENV * (MAX_VAR_NAME + MAX_VAR_VALUE) * 6 + 2 * MAX_PATH * 6 + (1 << 12)) as u64;

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn var_name_ok(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= MAX_VAR_NAME
        && bytes.next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn path_ok(path: &Path, most: usize) -> bool {
    path.is_absolute() && path.to_str().is_some_and(|s| s.len() <= most && !s.contains('\0'))
}

pub fn check(r: &Record) -> Result<(), Refused> {
    if !name_ok(&r.name) {
        return Err(Refused::Bound("name"));
    }
    if !path_ok(&r.cwd, MAX_PATH) {
        return Err(Refused::Bound("cwd"));
    }
    if r.agent_socket.as_deref().is_some_and(|p| !path_ok(p, MAX_SOCKET)) {
        return Err(Refused::Bound("agent_socket"));
    }
    if r.rows == 0 || r.cols == 0 {
        return Err(Refused::Bound("size"));
    }
    if r.replay.len() > MAX_REPLAY {
        return Err(Refused::Bound("replay"));
    }
    if r.env.len() > MAX_ENV {
        return Err(Refused::Bound("env"));
    }
    for (i, (name, value)) in r.env.iter().enumerate() {
        let twice = r.env[..i].iter().any(|(k, _)| k == name);
        if !var_name_ok(name) || value.len() > MAX_VAR_VALUE || value.contains('\0') || twice {
            return Err(Refused::Bound("env"));
        }
    }
    Ok(())
}

pub fn encode(r: &Record) -> Vec<u8> {
    // The version comes first, so that a reader that finds another one
    // stops before it reads a field of a form that it does not know.
    let env: Vec<Value> = r.env.iter().map(|(k, v)| json!([k, v])).collect();
    let exit = match r.exit {
        None => Value::Null,
        Some(Exit::Code(c)) => json!({"code": c}),
        Some(Exit::Signal(s)) => json!({"signal": s}),
    };
    let text = json!({
        "version": VERSION,
        "name": r.name,
        "cwd": r.cwd,
        "env": env,
        "rows": r.rows,
        "cols": r.cols,
        "exit": exit,
        "agent_socket": r.agent_socket,
        "replay": hex::encode(&r.replay),
    });
    let mut out = serde_json::to_vec(&text).unwrap_or_default();
    out.push(b'\n');
    out
}

pub fn decode(bytes: &[u8]) -> Result<Record, Refused> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(Refused::Bound("file"));
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| if e.is_eof() { Refused::CutShort } else { Refused::Damaged("not a JSON object") })?;
    let Value::Object(map) = value else { return Err(Refused::Damaged("not an object")) };
    match map.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        Some(other) => return Err(Refused::Version(other)),
        None => return Err(Refused::Damaged("no version")),
    }
    let record = fields(&map)?;
    check(&record)?;
    Ok(record)
}

fn text<'a>(map: &'a Map<String, Value>, key: &'static str) -> Result<&'a str, Refused> {
    map.get(key).and_then(Value::as_str).ok_or(Refused::Damaged(key))
}

fn small(map: &Map<String, Value>, key: &'static str) -> Result<u16, Refused> {
    map.get(key).and_then(Value::as_u64).and_then(|n| u16::try_from(n).ok()).ok_or(Refused::Damaged(key))
}

fn fields(map: &Map<String, Value>) -> Result<Record, Refused> {
    let agent_socket = match map.get("agent_socket") {
        Some(Value::Null) | None => None,
        Some(Value::String(s)) => Some(PathBuf::from(s)),
        Some(_) => return Err(Refused::Damaged("agent_socket")),
    };
    let exit = match map.get("exit") {
        Some(Value::Null) | None => None,
        Some(Value::Object(o)) => {
            let n = |k: &str| o.get(k).and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok());
            match (n("code"), n("signal")) {
                (Some(c), None) => Some(Exit::Code(c)),
                (None, Some(s)) => Some(Exit::Signal(s)),
                _ => return Err(Refused::Damaged("exit")),
            }
        }
        Some(_) => return Err(Refused::Damaged("exit")),
    };
    let mut env = Vec::new();
    for pair in map.get("env").and_then(Value::as_array).ok_or(Refused::Damaged("env"))? {
        match pair.as_array().map(Vec::as_slice) {
            Some([Value::String(k), Value::String(v)]) => env.push((k.clone(), v.clone())),
            _ => return Err(Refused::Damaged("env")),
        }
    }
    let replay = hex::decode(text(map, "replay")?).ok_or(Refused::Damaged("replay"))?;
    Ok(Record {
        name: text(map, "name")?.to_owned(),
        cwd: PathBuf::from(text(map, "cwd")?),
        env,
        rows: small(map, "rows")?,
        cols: small(map, "cols")?,
        replay,
        exit,
        agent_socket,
    })
}
