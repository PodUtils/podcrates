//! The party of each service as a filter, and the effective set as JSON
//! (feature `json`).

use pod_services::{Catalog, Party};

/// The parties of the built-in files that are PodUtils or its owner.
const OWN: [&str; 2] = ["PodUtils", "ajam.dev, the owner of PodUtils"];

#[test]
fn a_built_in_service_is_own_only_when_podutils_or_its_owner_runs_it() {
    for s in pod_services::all() {
        let want = if OWN.contains(&s.party()) { Party::Own } else { Party::Third };
        assert_eq!(s.of_party(), want, "{}: the party {:?} and the key own differ", s.id(), s.party());
    }
    assert_eq!(pod_services::get("ajam-relay").unwrap().of_party(), Party::Own);
    assert_eq!(pod_services::get("cloudflare-doh").unwrap().of_party(), Party::Third);
}

#[test]
fn the_two_parties_split_the_set_and_keep_its_order() {
    let own: Vec<&str> = pod_services::of_party(Party::Own).map(|s| s.id()).collect();
    let third: Vec<&str> = pod_services::of_party(Party::Third).map(|s| s.id()).collect();
    assert!(!own.is_empty() && !third.is_empty());
    assert!(own.iter().all(|id| !third.contains(id)), "a service is of one party");
    assert_eq!(own.len() + third.len(), pod_services::all().len());
    let order: Vec<&str> = pod_services::all().iter().map(|s| s.id()).collect();
    for part in [&own, &third] {
        let at: Vec<usize> = part.iter().map(|id| order.iter().position(|o| o == id).unwrap()).collect();
        assert!(at.is_sorted(), "the filter keeps the order of the set");
    }
    let catalog = Catalog::new();
    let from_catalog: Vec<&str> = catalog.of_party(Party::Own).map(|s| s.id()).collect();
    assert_eq!(from_catalog, own, "the catalog with no overlay gives the built-in set");
}

#[cfg(feature = "overlay")]
#[test]
fn a_file_of_the_overlay_names_its_party() {
    const MINE: &str = r#"
id = "my-relay"
kind = "relay"
party = "The user"
own = true
about = "A relay of the user's own"

[[endpoint]]
name = "default"
scheme = "https"
host = "relay.example"
port = 443
source = { ruling = "the user's setting", read = 2026-11-06 }

[[watch]]
kind = "tls-name"
endpoint = "default"
"#;
    let theirs = MINE.replace("my-relay", "their-relay").replace("own = true\n", "");
    let catalog = Catalog::with_overlay([("mine.toml", MINE), ("theirs.toml", theirs.as_str())]).unwrap();
    let own: Vec<&str> = catalog.of_party(Party::Own).map(|s| s.id()).collect();
    assert!(own.contains(&"my-relay") && !own.contains(&"their-relay"), "{own:?}");
    assert!(catalog.of_party(Party::Third).any(|s| s.id() == "their-relay"), "no key own: a third party");
    assert_eq!(own.len(), pod_services::of_party(Party::Own).count() + 1);
}

#[cfg(feature = "json")]
#[test]
fn the_json_of_a_set_gives_each_service_with_its_side_and_its_urls() {
    let set = pod_services::json::document(pod_services::of_party(Party::Own));
    assert_eq!(set["version"], 1);
    let services = set["services"].as_array().unwrap();
    assert_eq!(services.len(), pod_services::of_party(Party::Own).count());
    assert!(services.iter().all(|s| s["side"] == "own"));
    let relay = services.iter().find(|s| s["id"] == "ajam-relay").unwrap();
    assert_eq!(relay["party"], "ajam.dev, the owner of PodUtils");
    assert_eq!(relay["rank"], 0);
    let first = pod_services::get("ajam-relay").unwrap().endpoints()[0].url();
    assert_eq!(relay["endpoints"][0]["url"], first.as_str());
    let third = pod_services::json::document(pod_services::of_party(Party::Third));
    assert!(third["services"].as_array().unwrap().iter().all(|s| s["side"] == "third"));
    let none = pod_services::json::document([]);
    assert_eq!(none, serde_json::json!({ "version": 1, "services": [] }));
}
