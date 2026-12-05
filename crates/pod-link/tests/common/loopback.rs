//! A way out that dials an address of the loopback, for the carriers that
//! dial through the way out of the caller with no TLS of `tcp` (irc,
//! syncthing).

use pod_core::{BoxFuture, Class, Connected, Dial, Failure, Stage, Target};
use tokio::net::TcpStream;

pub struct Loopback;

impl Dial for Loopback {
    fn label(&self) -> String {
        "test-loopback".into()
    }

    fn dial<'a>(&'a self, target: &'a Target, _: tokio::time::Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            let Target::Addr(addr) = target else {
                return Err(Failure::new(Stage::Dns, Class::NotFound, format!("{target}: the test resolves no name")));
            };
            let tcp = TcpStream::connect(addr)
                .await
                .map_err(|e| Failure::new(Stage::Connect, Class::of_io(e.kind()), e.to_string()))?;
            Ok(Connected::new(Box::new(tcp)))
        })
    }
}
