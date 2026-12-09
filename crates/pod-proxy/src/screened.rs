//! A dialer with the screen of one caller ([`crate::Dialer::screened`]).

use pod_core::{BoxFuture, Connected, Dial, Failure, Target};
use tokio::time::Instant;

use crate::dial::Dialer;
use crate::env::Scheme;
use crate::screen::Screen;

/// A [`Dial`] of a [`Dialer`] that checks each target with its own
/// [`Screen`]. The screen of the dialer does not apply to it. A guest flow
/// takes one, so that its policy does not reach the dials of the other
/// flows, nor the dials of the servers of a network.
pub struct Screened<'a> {
    pub(crate) dialer: &'a Dialer,
    pub(crate) screen: &'a dyn Screen,
}

impl Dial for Screened<'_> {
    fn label(&self) -> String {
        self.dialer.label()
    }

    fn proxy_label(&self, target: &Target) -> Option<String> {
        self.dialer.proxy_label(target)
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.dialer.dial_scheme(Scheme::Https, Some(self.screen), target, deadline))
    }

    fn dial_http<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.dialer.dial_scheme(Scheme::Http, Some(self.screen), target, deadline))
    }

    fn dial_addrs<'a>(
        &'a self,
        host: &'a str,
        addrs: &'a [std::net::SocketAddr],
        deadline: Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.dialer.addrs_screened(Some(self.screen), host, addrs, deadline))
    }

    fn names_inside(&self) -> bool {
        self.dialer.names_inside()
    }
}
