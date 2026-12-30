//! Check a link before OPEN. Three PINGs precede one optional DATA record.
//! An ACK confirms the upload. A fourth PING asks for the same DATA back.

use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{Decoder, Record, record};

pub const FEATURE: &str = "probe.v1";
pub const ECHOES: usize = 3;
/// A zero on the last PING ends the check without a transfer.
pub const LAST_WITHOUT_DATA: u64 = 0;
pub const MAX_BYTES: usize = record::MAX_DATA;

pub(crate) fn offer(names: &mut Vec<String>) {
    if names.len() < record::MAX_FEATURES && !names.iter().any(|name| name == FEATURE) {
        names.push(FEATURE.into());
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Unexpected reply to the link check.")
}

async fn read(link: &mut (impl AsyncRead + Unpin), decoder: &mut Decoder) -> io::Result<Record> {
    let mut buf = vec![0; 4096];
    loop {
        if let Some(record) = decoder.next().map_err(io::Error::other)? {
            return match record {
                Record::Refuse { reason, .. } => Err(io::Error::new(io::ErrorKind::PermissionDenied, reason)),
                _ => Ok(record),
            };
        }
        let n = link.read(&mut buf).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        decoder.push(&buf[..n]);
    }
}

async fn send(link: &mut (impl AsyncWrite + Unpin), record: Record) -> io::Result<()> {
    link.write_all(&record.to_bytes().map_err(io::Error::other)?).await?;
    link.flush().await
}

pub(crate) async fn respond<L: AsyncRead + AsyncWrite + Unpin>(link: &mut L, decoder: &mut Decoder) -> io::Error {
    let exchange = async {
        for expected in 1..=ECHOES as u64 {
            let value = if expected == 1 {
                1
            } else {
                let Record::Ping { value } = read(link, decoder).await? else { return Err(invalid()) };
                value
            };
            // The relay waits for the node to close its side first.
            let last = expected == ECHOES as u64 && value == LAST_WITHOUT_DATA;
            if value != expected && !last {
                return Err(invalid());
            }
            send(link, Record::Pong { value, offset: 0 }).await?;
            if last {
                return Ok(());
            }
        }
        let Record::Data { offset: 0, bytes } = read(link, decoder).await? else { return Err(invalid()) };
        send(link, Record::Ack { offset: bytes.len() as u64 }).await?;
        if read(link, decoder).await? != (Record::Ping { value: 4 }) {
            return Err(invalid());
        }
        send(link, Record::Data { offset: 0, bytes }).await
    };
    exchange.await.err().unwrap_or_else(|| io::Error::new(io::ErrorKind::ConnectionAborted, "Link check complete."))
}

/// The stream and its decoder stay together across the measurements.
pub struct Probe<L> {
    link: L,
    decoder: Decoder,
}

impl<L: AsyncRead + AsyncWrite + Unpin> Probe<L> {
    /// Read the whole greeting. An older peer gives None.
    pub async fn greet(mut link: L) -> io::Result<Option<Self>> {
        let mut decoder = Decoder::new();
        let Record::Greeting(hello) = read(&mut link, &mut decoder).await? else { return Err(invalid()) };
        if hello.version == 0 || !hello.role.is_far() {
            return Err(invalid());
        }
        Ok(hello.features.iter().any(|name| name == FEATURE).then_some(Self { link, decoder }))
    }

    /// Send the next PING, numbered from one through ECHOES.
    /// Use LAST_WITHOUT_DATA in place of ECHOES for a check without a transfer.
    pub async fn echo(&mut self, value: u64) -> io::Result<()> {
        send(&mut self.link, Record::Ping { value }).await?;
        if read(&mut self.link, &mut self.decoder).await? != (Record::Pong { value, offset: 0 }) {
            return Err(invalid());
        }
        Ok(())
    }

    /// Write one bounded block and wait for its acknowledgement.
    pub async fn upload(&mut self, n: usize) -> io::Result<()> {
        if n > MAX_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Too many bytes for one link check."));
        }
        send(&mut self.link, Record::Data { offset: 0, bytes: vec![0x5a; n] }).await?;
        if read(&mut self.link, &mut self.decoder).await? != (Record::Ack { offset: n as u64 }) {
            return Err(invalid());
        }
        Ok(())
    }

    /// Request the uploaded block and check its bytes.
    pub async fn download(&mut self, n: usize) -> io::Result<()> {
        send(&mut self.link, Record::Ping { value: 4 }).await?;
        match read(&mut self.link, &mut self.decoder).await? {
            Record::Data { offset: 0, bytes } if bytes.len() == n && bytes.iter().all(|&b| b == 0x5a) => Ok(()),
            _ => Err(invalid()),
        }
    }
}
