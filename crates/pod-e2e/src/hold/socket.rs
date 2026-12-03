//! The socket of a held channel's target, taken out of the target at a
//! move. This crate knows a tokio `TcpStream` and a `Prefixed` one; the
//! crate of each other kind gives its own [`Taker`] (`pod-relay` for the
//! `Prefixed<pod_proxy::Stream>` of its routes).

use std::any::Any;

use pod_core::Prefixed;
use tokio::net::TcpStream;

/// The words of a target that no taker knows.
pub(super) const NO_TAKER: &str = "its target is no TCP connection";

/// What a [`Taker`] makes of a target.
pub enum Socket {
    /// The socket of the target, for the next binary.
    Moved(std::net::TcpStream),
    /// A target of the taker's kind whose socket cannot move: why.
    Refused(String),
    /// A target of another kind, given back for the next taker.
    Other(Box<dyn Any + Send>),
}

/// The socket of a target of one kind, from the target boxed as the channel
/// held it.
pub type Taker = fn(Box<dyn Any + Send>) -> Socket;

/// The socket of `tcp`, out of tokio's reactor.
pub fn tcp(tcp: TcpStream) -> Socket {
    match tcp.into_std() {
        Ok(socket) => Socket::Moved(socket),
        Err(e) => Socket::Refused(format!("its connection to the target: {e}")),
    }
}

/// The stream under `prefixed`. A socket that moves cannot carry the bytes
/// that a reader gave back: they go with the stream only when the channel
/// read each of them already.
pub fn unprefixed<S>(prefixed: Prefixed<S>) -> Result<S, String> {
    match prefixed.into_parts() {
        (unread, stream) if unread.is_empty() => Ok(stream),
        (unread, _) => Err(format!(
            "its target gave back {} bytes that the channel did not read yet, and a socket that moves cannot carry them",
            unread.len()
        )),
    }
}

/// This crate's taker: a tokio `TcpStream`, plain or `Prefixed`.
pub(super) fn own(target: Box<dyn Any + Send>) -> Socket {
    let target = match target.downcast::<TcpStream>() {
        Ok(stream) => return tcp(*stream),
        Err(target) => target,
    };
    match target.downcast::<Prefixed<TcpStream>>() {
        Ok(prefixed) => match unprefixed(*prefixed) {
            Ok(stream) => tcp(stream),
            Err(why) => Socket::Refused(why),
        },
        Err(other) => Socket::Other(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    /// Both ends of a connection on the loopback.
    async fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let near = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let (far, _) = listener.accept().await.unwrap();
        (near, far)
    }

    fn moved(socket: Socket) -> std::net::TcpStream {
        match socket {
            Socket::Moved(socket) => socket,
            Socket::Refused(why) => panic!("refused: {why}"),
            Socket::Other(_) => panic!("not taken"),
        }
    }

    #[tokio::test]
    async fn a_tcp_target_plain_or_with_each_byte_read_gives_its_socket() {
        pod_testkit::need_loopback!();
        let (near, _far) = pair().await;
        let at = near.local_addr().unwrap();
        assert_eq!(moved(own(Box::new(near))).local_addr().unwrap(), at);
        let (near, _far) = pair().await;
        let at = near.local_addr().unwrap();
        let mut prefixed = Prefixed::new(b"line".to_vec(), near);
        let mut line = [0u8; 4];
        prefixed.read_exact(&mut line).await.unwrap();
        assert_eq!(moved(own(Box::new(prefixed))).local_addr().unwrap(), at, "each byte given back was read");
    }

    #[tokio::test]
    async fn bytes_given_back_and_not_read_refuse_the_move_with_their_count() {
        pod_testkit::need_loopback!();
        let (near, _far) = pair().await;
        match own(Box::new(Prefixed::new(b"SSH-2.0-x\r\n".to_vec(), near))) {
            Socket::Refused(why) => assert!(why.contains("gave back 11 bytes"), "{why}"),
            _ => panic!("a socket moved without the bytes given back"),
        }
    }

    #[test]
    fn a_target_of_another_kind_goes_to_the_next_taker() {
        let (pipe, _) = tokio::io::duplex(8);
        assert!(matches!(own(Box::new(pipe)), Socket::Other(_)));
    }
}
