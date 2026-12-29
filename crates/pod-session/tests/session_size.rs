//! The size of the client's session: its callers put it into futures of their
//! own, on threads with a stack of 1 MiB.

use pod_session::client::{self, Client};
use pod_session::resume::{self, Next};
use pod_session::{Ask, Ended, OsEntropy, Role, Sessions, Settings, far};
use tokio::io::DuplexStream;

#[tokio::test]
async fn the_future_of_a_session_is_small() {
    let settings = Settings::default();
    let (link, far_link) = tokio::io::duplex(1 << 16);
    let sessions = std::sync::Mutex::new(Sessions::new());
    let (mut ours, mut theirs) = (OsEntropy, OsEntropy);
    let (client, _far) = tokio::join!(
        client::start(link, Ask::New, settings, &mut ours),
        far::accept(far_link, Role::NODE, settings, &sessions, &mut theirs)
    );
    let client: Client<DuplexStream> = client.unwrap();
    let (app, _user) = tokio::io::duplex(64);
    let mut entropy = OsEntropy;
    let connect = |_: &Ended| async { Next::Stop("no link".into()) };
    let session = resume::run(client, app, connect, |_| (), &mut entropy);
    let size = std::mem::size_of_val(&session);
    assert!(size < 10 << 10, "{size} bytes");
}
