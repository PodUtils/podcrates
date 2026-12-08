//! The token of each relay (PodUtils/podssh#404, ask 3): the relay map
//! carries each token by its relay's URL, and a relay with no token gets
//! none.

use iroh::{RelayMode, RelayUrl};

use super::relay_mode;

fn url(text: &str) -> RelayUrl {
    text.parse().expect("a relay URL")
}

fn token_of(mode: &RelayMode, relay: &RelayUrl) -> Option<String> {
    let RelayMode::Custom(map) = mode else { panic!("a custom relay map: {mode:?}") };
    map.get(relay).expect("the relay is in the map").auth_token.clone()
}

#[test]
fn each_relay_takes_its_own_token_and_one_with_none_takes_none() {
    let (middleware, worker, n0) = (
        url("https://mw-lax-1.iroh.relay.ajam.dev"),
        url("https://iroh.relay.ajam.dev"),
        url("https://use1-1.relay.n0.iroh.link."),
    );
    let tokens = vec![(middleware.clone(), "made-up-a".to_string()), (worker.clone(), "made-up-b".to_string())];
    let mode = relay_mode(&[middleware.clone(), worker.clone(), n0.clone()], None, &tokens);
    assert_eq!(token_of(&mode, &middleware).as_deref(), Some("made-up-a"));
    assert_eq!(token_of(&mode, &worker).as_deref(), Some("made-up-b"));
    assert_eq!(token_of(&mode, &n0), None, "n0's relay gets no token");
    let RelayMode::Custom(map) = &mode else { unreachable!() };
    assert_eq!(map.len(), 3);
}

#[test]
fn a_token_of_a_relay_not_in_the_list_goes_nowhere() {
    let (listed, other) = (url("https://iroh.relay.ajam.dev"), url("https://relay.example"));
    let mode = relay_mode(std::slice::from_ref(&listed), Some(7842), &[(other, "made-up".to_string())]);
    assert_eq!(token_of(&mode, &listed), None);
    let RelayMode::Custom(map) = &mode else { unreachable!() };
    assert_eq!(map.len(), 1, "the token adds no relay");
}

#[test]
fn the_options_never_show_a_token() {
    let mut options = crate::test_relay::options();
    options.tokens = vec![(url("https://iroh.relay.ajam.dev"), "made-up-secret".to_string())];
    let shown = format!("{options:?}");
    assert!(!shown.contains("made-up-secret") && shown.contains("tokens: 1"), "{shown}");
}
