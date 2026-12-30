//! Check an in-memory road to a session peer.

use std::sync::{Arc, Mutex};

use pod_core::{BoxFuture, BoxedIo, NoEvents};
use pod_session::{OsEntropy, Role, Sessions, Settings, far};
use pod_ways::{Facts, Miss, Road, Ways, measure::Bounds};

struct Local(Facts);

impl Road for Local {
    fn facts(&self) -> &Facts {
        &self.0
    }

    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let (link, peer) = tokio::io::duplex(8192);
            tokio::spawn(async move {
                let sessions = Mutex::new(Sessions::new());
                let _ = far::accept(peer, Role::NODE, Settings::default(), &sessions, &mut OsEntropy).await;
            });
            Ok(Box::new(link) as BoxedIo)
        })
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), serde_json::Error> {
    let road = Local(Facts {
        id: "local".into(),
        kind: "memory".into(),
        provider: "local".into(),
        cost: 0,
        public: false,
        session_bytes: None,
        greeting_limit: None,
        rescue_only: false,
        sealed_only: false,
        data_limit: None,
    });
    let ways = Ways::new(vec![Arc::new(road)], &[], Arc::new(NoEvents));
    let rows = ways.measure(Bounds { rate_bytes: 8192, ..Bounds::default() }).await;
    for row in &rows {
        println!("{row}");
    }
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}
