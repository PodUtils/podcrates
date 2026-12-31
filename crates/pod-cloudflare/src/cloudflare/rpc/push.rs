//! Answer a configuration push on a node's QUIC RPC stream.
use super::*;

const MANAGER: u64 = 0xb48e_dfbd_aa25_db04;
const EXCEPTION_OVERLOADED: u16 = 1;
const MAX_PUSH: usize = (1 << 20) + (64 << 10);

pub(crate) async fn serve_push<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut R,
    writer: &mut W,
) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut bootstrap = Vec::new();
        while let Some(message) = Message::read_limited(reader, MAX_PUSH).await? {
            let root = message.root()?;
            let kind = root.get_u16(0);
            if kind == MSG_ABORT {
                break;
            }
            if !matches!(kind, MSG_CALL | MSG_BOOTSTRAP | MSG_FINISH) {
                continue;
            }
            let args = root.get_struct(0)?.or_fail(Stage::EdgeStream, Class::Protocol, "empty RPC message")?;
            let id = args.get_u32(0);
            let reply = match kind {
                MSG_FINISH => {
                    bootstrap.retain(|question| *question != id);
                    continue;
                }
                MSG_BOOTSTRAP => {
                    if bootstrap.contains(&id) {
                        our_bootstrap_return(id)
                    } else if bootstrap.len() == 16 {
                        exception_of_type(id, "too many outstanding bootstrap questions", EXCEPTION_OVERLOADED)
                    } else {
                        bootstrap.push(id);
                        our_bootstrap_return(id)
                    }
                }
                _ => answer(args, &bootstrap)?,
            };
            writer.write_all(&reply.to_bytes()).await.io_fail(Stage::EdgeStream, "answering the edge RPC")?;
            writer.flush().await.io_fail(Stage::EdgeStream, "sending the edge RPC answer")?;
        }
        Ok(())
    })
    .await
    .map_err(|_| crate::fail::new(Stage::EdgeStream, Class::Timeout, "the edge RPC stream timed out"))?
}

fn answer(call: StructReader<'_>, bootstrap: &[u32]) -> Result<Builder> {
    let id = call.get_u32(0);
    let target = call.get_struct(0)?;
    let ours = match target {
        Some(t) if t.get_u16(2) == 0 => t.get_u32(0) == OUR_EXPORT,
        Some(t) if t.get_u16(2) == 1 => match t.get_struct(0)? {
            Some(p) => p.empty_transform()? && bootstrap.contains(&p.get_u32(0)),
            None => false,
        },
        _ => false,
    };
    if !ours || (call.get_u64(1), call.get_u16(2)) != (MANAGER, 0) {
        return Ok(exception_return(id, "the client serves only configuration on its bootstrap capability"));
    }
    let version = match call.get_struct(1)? {
        Some(payload) => payload.get_struct(0)?.map_or(0, |p| p.get_u32(0)),
        None => 0,
    };
    let mut b = Builder::new();
    let root = b.init_root(1, 1);
    b.set_u16(root, 0, MSG_RETURN);
    let ret = b.init_struct(root, 0, 2, 1);
    b.set_u32(ret, 0, id);
    let payload = b.init_struct(ret, 0, 0, 2);
    let result = b.init_struct(payload, 0, 0, 1);
    let response = b.init_struct(result, 0, 1, 1);
    b.set_u32(response, 0, version);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOT: &[u8] = include_bytes!("../../../tests/fixtures/push/rpc-bootstrap.bin");
    const PUSH: &[u8] = include_bytes!("../../../tests/fixtures/push/rpc-call-update-configuration.bin");
    const IMPORT: &[u8] = include_bytes!("../../../tests/fixtures/push/rpc-call-update-configuration-imported.bin");
    const DONE: &[u8] = include_bytes!("../../../tests/fixtures/push/rpc-return-update-configuration.bin");

    #[tokio::test]
    async fn a_full_bootstrap_table_refuses_the_next_question() {
        let mut requests = Vec::new();
        for id in 0..=16 {
            let mut b = Builder::new();
            let root = b.init_root(1, 1);
            b.set_u16(root, 0, MSG_BOOTSTRAP);
            let boot = b.init_struct(root, 0, 1, 1);
            b.set_u32(boot, 0, id);
            requests.extend(b.to_bytes());
        }
        let mut replies = Vec::new();
        serve_push(&mut requests.as_slice(), &mut replies).await.unwrap();
        let mut bytes = replies.as_slice();
        for id in 0..=16 {
            let (reply, used) = Message::parse(bytes).unwrap().unwrap();
            let ret = reply.root().unwrap().get_struct(0).unwrap().unwrap();
            assert_eq!(ret.get_u32(0), id);
            assert_eq!(ret.get_u16(3), if id < 16 { RETURN_RESULTS } else { RETURN_EXCEPTION });
            bytes = &bytes[used..];
        }
        assert!(bytes.is_empty());
    }

    #[tokio::test]
    async fn a_push_on_each_form_of_the_capability_gets_its_version() {
        let bytes = [BOOT, PUSH, IMPORT].concat();
        let mut replies = Vec::new();
        serve_push(&mut &bytes[..], &mut replies).await.unwrap();
        let (first, used) = Message::parse(&replies).unwrap().unwrap();
        assert_eq!(imported_capability(&first).unwrap(), OUR_EXPORT);
        assert_eq!(&replies[used..], [DONE, DONE].concat());
    }

    #[tokio::test]
    async fn a_push_on_an_unknown_promise_gets_an_exception() {
        let mut replies = Vec::new();
        serve_push(&mut &PUSH[..], &mut replies).await.unwrap();
        let (reply, _) = Message::parse(&replies).unwrap().unwrap();
        assert_eq!(reply.root().unwrap().get_struct(0).unwrap().unwrap().get_u16(3), RETURN_EXCEPTION);
    }
}
