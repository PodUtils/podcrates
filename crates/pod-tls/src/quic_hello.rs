//! The hello of a QUIC connection, by the ECH of a [`Context`]: whatever
//! the features, so that a QUIC road of a crate that does not turn on `ech`
//! still holds back the hello that a TCP road of the binary seals.

use std::sync::Arc;

use crate::context::Context;
use crate::trust::Trust;

/// What a QUIC connection to a name sends as its first hello.
#[derive(Debug, Clone)]
pub enum QuicHello {
    /// A plain hello, of the caller's own configuration: ECH is off, the
    /// name is not one that it seals, or the TCP road goes plain too.
    Plain,
    /// A hello sealed with the name's list: this configuration (TLS 1.3
    /// alone, the context's provider, the roots of the trust, the ALPN).
    Sealed(Arc<rustls::ClientConfig>),
    /// No QUIC: a hello over QUIC would name a host that the TCP road seals,
    /// or that strict ECH keeps from a plain hello; why.
    Held(String),
}

impl Context {
    /// The hello of a QUIC connection to `server_name` under `trust`,
    /// offering `alpn`. A QUIC road reads no HTTPS record: it seals with the
    /// list that a TCP road of this context read. Under `on`, a name with no
    /// list read yet is held, and one that publishes none goes plain; under
    /// `strict`, each name with no list is held.
    pub fn quic_hello(&self, server_name: &str, trust: &Trust, alpn: &[&[u8]]) -> QuicHello {
        #[cfg(feature = "ech")]
        return crate::ech::quic_hello(self, server_name, trust, alpn);
        #[cfg(not(feature = "ech"))]
        {
            // ECH is in no build of this crate: the hello is plain.
            let _ = (server_name, trust, alpn);
            QuicHello::Plain
        }
    }
}
