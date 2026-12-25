//! The device record of an answer of the WARP API, read so that a field of
//! an unknown form costs that field and not the device
//! (PodUtils/podnet#1075).
//!
//! The service has made the device when it answers `POST /reg`: an answer
//! that is refused as a whole leaves a device that no one can use or remove.
//!
//! No text of this module holds a value of the answer. The answer has the
//! token of the device, and the override codes of a team. The errors of
//! serde quote the value that did not fit, so they stay out also.

use serde_json::Value;
use serde_path_to_error::{Path, Segment};

use crate::device::Device;

/// The most fields that an answer can lose one at a time. Above it, the
/// answer as a whole has another form, and only [`FIRST`] stays.
const MAX_LEFT_OUT: usize = 64;

/// The fields that name the device and give access to it.
const FIRST: [&str; 2] = ["id", "token"];

/// The other fields of [`Device`] that a later call needs.
const OTHER: [&str; 6] = ["account", "config", "key", "key_type", "policy", "tunnel_type"];

/// A device record, and the fields of its answer that are not in it.
#[derive(Debug)]
pub(crate) struct Answered {
    pub device: Device,
    /// The path of each field that did not fit, as `account.managed`; also
    /// `account` and `config` when the answer does not have them.
    pub left_out: Vec<String>,
}

/// Read the device of `answer`, the answer to `what`. Only the id has no
/// default: the error says why there is no device.
pub(crate) fn device(mut answer: Value, what: &str) -> Result<Answered, String> {
    let mut left_out: Vec<String> = Vec::new();
    let missing = ["account", "config"].into_iter().filter(|part| answer.get(part).is_none());
    left_out.extend(missing.map(String::from));
    loop {
        let err = match serde_path_to_error::deserialize::<_, Device>(&answer) {
            Ok(device) if device.id.is_empty() => return Err("the field id is empty".into()),
            Ok(device) => return Ok(Answered { device, left_out }),
            Err(err) => err,
        };
        let field = err.path().to_string();
        let Some(found) = take(&mut answer, err.path()) else {
            return Err("it has no field id with a string".into());
        };
        if left_out.len() >= MAX_LEFT_OUT {
            tracing::warn!("{what}: the WARP API answer has an unknown form; only its id and its token are kept");
            if let Value::Object(map) = &mut answer {
                map.retain(|key, _| FIRST.contains(&key.as_str()));
            }
            left_out.extend(OTHER.map(String::from));
            continue;
        }
        // A null is a field with no value.
        if found.is_null() {
            tracing::debug!(%field, "{what}: a field of the WARP API answer is null");
        } else {
            tracing::warn!(
                %field,
                found = form(&found),
                "{what}: a field of the WARP API answer has an unknown form; the device is kept without it"
            );
        }
        left_out.push(field);
    }
}

/// Take the value at `path` out of `answer`. None when the path names no
/// value: the record as a whole did not fit, or a field is missing.
fn take(answer: &mut Value, path: &Path) -> Option<Value> {
    let steps: Vec<&Segment> = path.iter().collect();
    let (last, parents) = steps.split_last()?;
    let mut at = answer;
    for step in parents {
        at = match step {
            Segment::Map { key } => at.get_mut(key.as_str())?,
            Segment::Seq { index } => at.get_mut(*index)?,
            _ => return None,
        };
    }
    match (last, at) {
        (Segment::Map { key }, Value::Object(map)) => map.remove(key.as_str()),
        (Segment::Seq { index }, Value::Array(items)) if *index < items.len() => Some(items.remove(*index)),
        _ => None,
    }
}

/// The form of a JSON value, with nothing of its contents.
fn form(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

impl Answered {
    /// Whether a field of `part`, or `part` itself, is left out.
    pub(crate) fn lost(&self, part: &str) -> bool {
        self.left_out
            .iter()
            .any(|field| field.strip_prefix(part).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '['])))
    }

    /// Whether the fields that are left out took the key or the address of
    /// the front door.
    fn lost_door(&self) -> bool {
        self.lost("config")
            && (self.device.peer_public_key_pem().is_none() || self.device.masque_endpoints().is_empty())
    }

    /// Whether the fields that are left out took what a session needs: the
    /// front door, or the address of the device. An answer that itself names
    /// no door lost nothing: it is a record still ([`crate::Door::Pinned`]).
    pub(crate) fn lost_config(&self) -> bool {
        self.lost_door() || (self.lost("config") && self.device.local_address().is_none())
    }

    /// The device of this answer. Each field that the answer lost comes from
    /// `old`, the record of the same device before the call; a field that the
    /// answer has stays.
    pub(crate) fn over(self, old: &Device) -> Device {
        let (Ok(mut new), Ok(old)) = (serde_json::to_value(&self.device), serde_json::to_value(old)) else {
            return self.device;
        };
        for field in &self.left_out {
            // A part of one peer does not fit another list of peers: the list
            // comes back as a whole, and only when it lost its door.
            let field = match field.split_once('[') {
                Some(_) if !self.lost_door() => continue,
                Some((list, _)) => list,
                None => field.as_str(),
            };
            let pointer = format!("/{}", field.replace('.', "/"));
            let (Some(value), Some((parent, key))) = (old.pointer(&pointer), pointer.rsplit_once('/')) else {
                continue;
            };
            if let Some(Value::Object(parent)) = new.pointer_mut(parent) {
                parent.insert(key.to_string(), value.clone());
            }
        }
        serde_json::from_value(new).unwrap_or(self.device)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer() -> Value {
        json!({
            "id": "device-1",
            "token": "t0ps3cret",
            "tunnel_type": "masque",
            "account": {"id": "account-1", "account_type": "team", "managed": "not_api_managed", "organization": "Example Org"},
            "config": {
                "client_id": "AQID",
                "peers": [{
                    "public_key": "-----BEGIN PUBLIC KEY-----\nAA==\n-----END PUBLIC KEY-----\n",
                    "endpoint": {"host": "door.example:2408", "v4": "192.0.2.1:0", "v6": "", "ports": [443, 500]}
                }],
                "interface": {"addresses": {"v4": "172.16.0.2", "v6": ""}}
            }
        })
    }

    #[test]
    fn an_answer_that_fits_leaves_no_field_out() {
        let read = device(answer(), "POST /reg").unwrap();
        assert!(read.left_out.is_empty(), "{:?}", read.left_out);
        assert_eq!(read.device.account.managed, "not_api_managed");
        assert!(!read.lost_config());
    }

    /// Each field but the id can have an unknown form: the device, its token
    /// and the other fields stay, and the path names the field.
    #[test]
    fn a_field_of_an_unknown_form_is_left_out_alone() {
        let mut odd = answer();
        odd["account"]["license"] = json!({"key": "s3cret"});
        odd["account"]["organization"] = json!(7);
        odd["config"]["peers"][0]["endpoint"]["ports"] = json!([443, "s3cret", 500]);
        odd["policy"] = json!({"post_quantum": true, "tunnel_protocol": "masque"});
        odd["name"] = Value::Null;
        let read = device(odd, "POST /reg").unwrap();
        let mut left_out = read.left_out.clone();
        left_out.sort();
        assert_eq!(
            left_out,
            [
                "account.license",
                "account.organization",
                "config.peers[0].endpoint.ports[1]",
                "name",
                "policy.post_quantum"
            ]
        );
        let kept = &read.device;
        assert_eq!((kept.id.as_str(), kept.token.as_str()), ("device-1", "t0ps3cret"));
        assert_eq!((kept.account.id.as_str(), kept.account.managed.as_str()), ("account-1", "not_api_managed"));
        assert_eq!(kept.config.peers[0].endpoint.ports, [443, 500]);
        assert_eq!(kept.policy.tunnel_protocol, "masque");
        assert!(!read.lost_config(), "the door is there");
    }

    /// No device without an id; the text of the error holds no value.
    #[test]
    fn an_answer_with_no_id_is_no_device() {
        for id in [Value::Null, json!(17_171_717), json!("")] {
            let mut odd = answer();
            odd["id"] = id;
            let err = device(odd, "POST /reg").unwrap_err();
            assert!(err.contains("the field id") || err.contains("no field id"), "{err}");
            assert!(!err.contains("t0ps3cret") && !err.contains("17171717"), "{err}");
        }
        for whole in [json!([1, 2]), json!("s3cret"), Value::Null, json!({})] {
            let err = device(whole, "POST /reg").unwrap_err();
            assert!(!err.contains("s3cret"), "{err}");
        }
    }

    /// An answer that has another form as a whole still gives the id and the
    /// token: the device exists, and the caller can enrol or remove it.
    #[test]
    fn an_answer_of_another_form_keeps_the_id_and_the_token() {
        let old = device(answer(), "POST /reg").unwrap().device;
        let mut odd = answer();
        odd["config"]["peers"][0]["endpoint"]["ports"] = (0..100).map(|_| json!("s3cret")).collect();
        let read = device(odd, "GET /reg/{id}").unwrap();
        assert_eq!((read.device.id.as_str(), read.device.token.as_str()), ("device-1", "t0ps3cret"));
        assert!(read.lost_config() && read.lost("account"));
        let kept = read.over(&old);
        assert_eq!(kept.tunnel_type, "masque");
        assert_eq!(kept.masque_endpoints(), old.masque_endpoints());
    }

    /// A later answer that lost the door or the account keeps those of the
    /// record before it; one that has them gives its own.
    #[test]
    fn a_part_that_an_answer_lost_comes_from_the_record_before_it() {
        let old = device(answer(), "POST /reg").unwrap().device;
        for (part, value) in [
            ("peers", json!("none")),
            ("interface", json!("none")),
            ("peers", json!([{"public_key": 1, "endpoint": 2}])),
        ] {
            let mut odd = answer();
            odd["config"][part] = value;
            let read = device(odd, "GET /reg/{id}").unwrap();
            assert!(read.lost_config(), "{part}");
            let kept = read.over(&old);
            assert_eq!(kept.masque_endpoints(), old.masque_endpoints());
            assert_eq!(kept.local_address(), old.local_address());
        }
        let mut odd = answer();
        odd.as_object_mut().unwrap().remove("account");
        assert_eq!(device(odd, "GET /reg/{id}").unwrap().over(&old).account.id, "account-1");
    }

    /// What the answer has stays, and what it lost comes back field by field.
    /// The tunnel type is one: a record without it is a device that is not
    /// enrolled, and the next start would register another one.
    #[test]
    fn a_later_answer_keeps_its_own_fields_beside_the_lost_ones() {
        let mut first = answer();
        first["account"]["license"] = json!("licence-of-the-test");
        let old = device(first, "POST /reg").unwrap().device;
        let mut moved = answer();
        moved["config"]["peers"][0]["endpoint"]["v4"] = json!("192.0.2.9:0");
        moved["config"]["interface"] = json!(5);
        moved["config"]["client_id"] = json!(5);
        moved["account"]["license"] = json!(false);
        moved["account"]["organization"] = json!("Other Org");
        moved["tunnel_type"] = Value::Null;
        let kept = device(moved, "GET /reg/{id}").unwrap().over(&old);
        assert_eq!(kept.masque_endpoint(), Some("192.0.2.9:443".parse().unwrap()), "the new door");
        assert_eq!(kept.local_address(), old.local_address());
        assert_eq!(kept.config.client_id, "AQID");
        assert_eq!(kept.account.license, "licence-of-the-test");
        assert_eq!(kept.account.organization, "Other Org");
        assert_eq!(kept.tunnel_type, "masque");
    }
}
