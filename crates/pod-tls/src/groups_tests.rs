use std::sync::{Arc, Mutex};

use rustls::{NamedGroup, ProtocolVersion};

use super::*;

const NOW: i64 = 1_790_000_000_000;
/// P-256's number in TLS's registry of groups, and X25519's.
const P256: u16 = 23;
const X25519: u16 = 29;

/// A file of the test's memory, as the cache would keep it.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Option<String>>>);

impl GroupFile for Memory {
    fn load(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn store(&self, text: &[u8]) {
        *self.0.lock().unwrap() = Some(String::from_utf8_lossy(text).into_owned());
    }
}

/// The text that one group gives is read back to the same groups; a name
/// is kept as DNS compares it.
#[test]
fn the_file_reads_back_what_it_kept() {
    let mut groups = Groups::default();
    assert!(groups.took("Relay.Example.", P256, NOW));
    assert!(groups.took("2001:db8::1", X25519, NOW - 5));
    let text = groups.text();
    assert!(text.starts_with(&format!("{HEADER}\n")), "{text}");
    assert!(text.contains("relay.example 23 1790000000000\n"), "{text}");
    assert_eq!(Groups::read(&text, NOW), Ok(groups.clone()));
    assert_eq!(groups.group("RELAY.example"), Some(P256));
    assert_eq!(groups.group("other.example"), None);
}

/// The same group within a day is not written again; another group is, and
/// so is the same one a day later.
#[test]
fn a_group_is_written_when_it_changed_or_aged() {
    let mut groups = Groups::default();
    assert!(groups.took("relay.example", P256, NOW));
    assert!(!groups.took("relay.example", P256, NOW + 1000), "the same group within the day");
    assert!(groups.took("relay.example", X25519, NOW + 2000), "another group");
    assert!(groups.took("relay.example", X25519, NOW + 2000 + REFRESH_MS), "a day later");
    assert!(!groups.took("a name with spaces", P256, NOW), "a name that no line could hold");
}

/// Past [`MOST`], the server that took its group longest ago goes, also from
/// a file that holds more.
#[test]
fn the_servers_are_bounded() {
    let mut groups = Groups::default();
    for i in 0..=MOST as i64 {
        groups.took(&format!("h{i}.example"), P256, NOW + i);
    }
    assert_eq!(groups.servers.len(), MOST);
    assert_eq!(groups.group("h0.example"), None, "the oldest went");
    let mut text = groups.text();
    text.push_str("h0.example 23 1790000000001\nlate.example 23 1790000009999\n");
    let read = Groups::read(&text, NOW + 10_000).expect("the file reads");
    assert_eq!(read.servers.len(), MOST);
    assert_eq!(read.group("late.example"), Some(P256));
}

/// A group older than [`MAX_AGE_MS`] is not read.
#[test]
fn an_old_group_is_forgotten() {
    let text = format!("{HEADER}\nold.example 23 {}\nnew.example 23 {}\n", NOW - MAX_AGE_MS - 1, NOW - 1);
    let groups = Groups::read(&text, NOW).expect("the file reads");
    assert_eq!(groups.group("old.example"), None);
    assert_eq!(groups.group("new.example"), Some(P256));
}

/// A file that does not read is refused whole, with why.
#[test]
fn a_file_that_does_not_read_is_refused_whole() {
    for (text, why) in [
        (String::new(), "first line"),
        ("not the format\n".to_string(), "first line"),
        (format!("{HEADER}\nrelay.example 23\n"), "line 2"),
        (format!("{HEADER}\nok.example 23 1\nrelay.example x 1\n"), "line 3"),
        (format!("{HEADER}\nrelay.example 23 soon\n"), "line 2"),
        (format!("{HEADER}\nrelay/example 23 1\n"), "line 2"),
        (format!("{HEADER}\nrelay.example 65536 1\n"), "line 2"),
    ] {
        let text = text.as_str();
        let refused = Groups::read(text, NOW).expect_err(text);
        assert!(refused.contains(why), "{text:?}: {refused}");
    }
}

/// A run's groups come from its file, and go to it when a server took
/// another; a later run with the same file reads them.
#[test]
fn a_later_run_reads_the_group_that_a_run_kept() {
    let file = Memory::default();
    let first = Kept::new();
    assert_eq!(first.group("relay.example"), None, "no file, no group");
    assert!(first.keep_in(Box::new(file.clone())));
    assert!(!first.keep_in(Box::new(Memory::default())), "the first file stays");
    first.took("relay.example", P256);
    assert!(file.load().is_some_and(|text| text.contains("relay.example 23 ")));
    let later = Kept::new();
    later.keep_in(Box::new(file.clone()));
    assert_eq!(later.group("relay.example"), Some(P256));
    assert_eq!(later.take_note(), None);
}

/// A file that does not read gives no group and a note, once; the next
/// group taken writes the file again in the format.
#[test]
fn a_file_set_aside_is_said_once_and_made_again() {
    let file = Memory(Arc::new(Mutex::new(Some("garbage".into()))));
    let kept = Kept::new();
    kept.keep_in(Box::new(file.clone()));
    assert_eq!(kept.group("relay.example"), None);
    let note = kept.take_note().expect("a note");
    assert!(note.contains("set aside") && note.contains("first line"), "{note}");
    assert_eq!(kept.take_note(), None, "said once");
    kept.took("relay.example", P256);
    assert!(file.load().is_some_and(|text| text.starts_with(HEADER)));
}

/// A group taken before the file was given is kept over the file's.
#[test]
fn a_group_of_this_process_wins_over_the_file() {
    let file = Memory(Arc::new(Mutex::new(Some(format!("{HEADER}\nrelay.example {X25519} {}\n", now_ms())))));
    let kept = Kept::new();
    kept.took("relay.example", P256);
    kept.keep_in(Box::new(file));
    assert_eq!(kept.group("relay.example"), Some(P256));
    let shown = format!("{kept:?}");
    assert!(shown.contains("servers: 1") && !shown.contains("relay.example"), "{shown}");
}

/// A file of version 1, from a binary before the hybrid group, reads as
/// empty with no note: each of its hints can put X25519 before the hybrid
/// group.
#[test]
fn a_groups_file_of_version_1_reads_as_empty() {
    assert_eq!(HEADER, "pod-tls groups 2");
    let text = format!("pod-tls groups 1\nrelay.example {X25519} {NOW}\n");
    assert_eq!(Groups::read(&text, NOW), Ok(Groups::default()));
    let kept = Kept::new();
    kept.keep_in(Box::new(Memory(Arc::new(Mutex::new(Some(text))))));
    assert_eq!(kept.group("relay.example"), None);
    assert_eq!(kept.take_note(), None, "no note: the file is old, not broken");
}

#[test]
fn the_post_quantum_groups_and_their_classical_part() {
    let p384_mlkem1024 = NamedGroup::Unknown(0x11ed);
    for group in [NamedGroup::X25519MLKEM768, NamedGroup::secp256r1MLKEM768, p384_mlkem1024, NamedGroup::MLKEM768] {
        assert!(is_post_quantum(group), "{group:?}");
    }
    for group in [NamedGroup::X25519, NamedGroup::secp256r1, NamedGroup::secp384r1, NamedGroup::FFDHE2048] {
        assert!(!is_post_quantum(group), "{group:?}");
        assert_eq!(classical_part(group), None, "{group:?}");
    }
    assert_eq!(classical_part(NamedGroup::X25519MLKEM768), Some(NamedGroup::X25519));
    assert_eq!(classical_part(NamedGroup::secp256r1MLKEM768), Some(NamedGroup::secp256r1));
    assert_eq!(classical_part(p384_mlkem1024), Some(NamedGroup::secp384r1));
    assert_eq!(classical_part(NamedGroup::MLKEM768), None, "ML-KEM alone has no classical part");
}

/// A connection is hybrid only in TLS 1.3 with a post-quantum group.
#[test]
fn the_group_taken_is_named_hybrid_or_classical() {
    let taken = |group, version| Taken { group, version: Some(version) };
    let tls13 = ProtocolVersion::TLSv1_3;
    let hybrid = taken(Some(NamedGroup::X25519MLKEM768), tls13);
    assert!(hybrid.hybrid());
    assert_eq!(hybrid.to_string(), "X25519MLKEM768 (hybrid)");
    assert_eq!(taken(Some(NamedGroup::X25519), tls13).to_string(), "X25519 (classical)");
    assert!(!taken(Some(NamedGroup::X25519MLKEM768), ProtocolVersion::TLSv1_2).hybrid());
    assert_eq!(taken(None, ProtocolVersion::TLSv1_2).to_string(), "no key exchange (classical)");
    assert_eq!(taken(Some(NamedGroup::Unknown(0x11ed)), tls13).to_string(), "SecP384r1MLKEM1024 (hybrid)");
}

/// The group of this run names the connection; a group of the file of an
/// earlier run does not.
#[test]
fn the_groups_of_this_run_name_the_group_taken() {
    let file = Memory(Arc::new(Mutex::new(Some(format!("{HEADER}\nold.example {X25519} {}\n", now_ms())))));
    let kept = Kept::new();
    kept.keep_in(Box::new(file));
    kept.took("Relay.Example", u16::from(NamedGroup::X25519MLKEM768));
    let taken = kept.taken("relay.example").expect("the group of this run");
    assert_eq!(taken.group, Some(NamedGroup::X25519MLKEM768));
    assert!(taken.hybrid());
    assert_eq!(kept.group("old.example"), Some(X25519));
    assert_eq!(kept.taken("old.example"), None, "a hint of an earlier run is no connection");
}
