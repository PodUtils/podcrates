use super::*;

/// The header of a message of `kind` with a body of `len` bytes.
fn head(kind: i32, len: u32) -> Vec<u8> {
    [MAGIC.to_be_bytes(), kind.to_be_bytes(), len.to_be_bytes()].concat()
}

fn invitation() -> Message {
    Message::SessionInvitation {
        from: vec![0xaa; 32],
        key: b"key-01".to_vec(),
        address: vec![127, 0, 0, 1],
        port: 22067,
        server_socket: true,
    }
}

#[test]
fn each_message_has_its_bytes() {
    let rows: Vec<(Message, Vec<u8>)> = vec![
        (Message::Ping, head(0, 0)),
        (Message::Pong, head(1, 0)),
        (Message::RelayFull, head(7, 0)),
        (Message::JoinRelayRequest { token: String::new() }, [head(2, 4), vec![0; 4]].concat()),
        (
            Message::JoinRelayRequest { token: "abcde".into() },
            [head(2, 12), vec![0, 0, 0, 5], b"abcde\0\0\0".to_vec()].concat(),
        ),
        (Message::JoinSessionRequest { key: vec![1, 2, 3, 4] }, [head(3, 8), vec![0, 0, 0, 4, 1, 2, 3, 4]].concat()),
        (
            Message::Response { code: 0, message: "success".into() },
            [head(4, 16), vec![0, 0, 0, 0, 0, 0, 0, 7], b"success\0".to_vec()].concat(),
        ),
        (Message::ConnectRequest { id: vec![9; 2] }, [head(5, 8), vec![0, 0, 0, 2, 9, 9, 0, 0]].concat()),
        (
            invitation(),
            [
                head(6, 36 + 12 + 8 + 8),
                [vec![0, 0, 0, 32], vec![0xaa; 32]].concat(),
                vec![0, 0, 0, 6],
                b"key-01\0\0".to_vec(),
                vec![0, 0, 0, 4, 127, 0, 0, 1],
                vec![0, 0, 0x56, 0x33, 0, 0, 0, 1],
            ]
            .concat(),
        ),
    ];
    for (message, bytes) in rows {
        assert_eq!(encode(&message).unwrap(), bytes, "{message:?}");
        assert_eq!(decode_frame(&bytes).unwrap(), message, "{message:?}");
    }
}

#[test]
fn a_join_relay_request_of_an_older_device_has_no_token() {
    assert_eq!(decode(kind::JOIN_RELAY_REQUEST, &[]).unwrap(), Message::JoinRelayRequest { token: String::new() });
}

#[test]
fn each_field_round_trips_at_each_padding() {
    for len in 0..=OPAQUE_MAX {
        let bytes: Vec<u8> = (0..len as u8).collect();
        for message in [
            Message::JoinSessionRequest { key: bytes.clone() },
            Message::ConnectRequest { id: bytes.clone() },
            Message::Response { code: -1, message: "x".repeat(len) },
            Message::SessionInvitation {
                from: bytes.clone(),
                key: bytes.clone(),
                address: bytes.clone(),
                port: u16::MAX,
                server_socket: false,
            },
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(frame.len() % 4, 0);
            assert_eq!(decode_frame(&frame).unwrap(), message);
        }
    }
}

#[test]
fn a_field_over_its_limit_is_refused_both_ways() {
    let long = vec![0u8; OPAQUE_MAX + 1];
    for message in [
        Message::JoinSessionRequest { key: long.clone() },
        Message::ConnectRequest { id: long.clone() },
        Message::SessionInvitation { from: long, key: vec![], address: vec![], port: 1, server_socket: false },
    ] {
        assert!(matches!(encode(&message), Err(WireError::Long { .. })), "{message:?}");
    }
    assert!(encode(&Message::Response { code: 0, message: "m".repeat(BODY_MAX) }).is_err());
    // A key of 33 bytes on the wire.
    let body = [vec![0, 0, 0, 33], vec![0; 36]].concat();
    assert!(matches!(decode(kind::JOIN_SESSION_REQUEST, &body), Err(WireError::Long { field: "key", .. })));
}

#[test]
fn a_bad_header_is_refused() {
    let mut bad_magic = head(0, 0);
    bad_magic[0] ^= 1;
    assert!(matches!(decode_frame(&bad_magic), Err(WireError::Magic(_))));
    assert!(matches!(decode_frame(&head(0, BODY_MAX as u32 + 1)), Err(WireError::Length(1025))));
    assert!(matches!(decode_frame(&head(0, u32::MAX)), Err(WireError::Length(-1))));
    assert!(matches!(decode_frame(&head(8, 0)), Err(WireError::Kind(8))));
    assert!(matches!(decode_frame(&head(0, 0)[..11]), Err(WireError::Short("header"))));
    assert!(header(&head(4, BODY_MAX as u32).try_into().unwrap()).is_ok(), "a body of the limit");
}

#[test]
fn a_malformed_body_is_refused() {
    let rows: Vec<(i32, Vec<u8>)> = vec![
        (kind::PING, vec![0; 4]),
        (kind::RESPONSE, vec![0, 0, 0]),
        (kind::RESPONSE, vec![0, 0, 0, 0, 0, 0, 0, 9, b'a']),
        (kind::RESPONSE, vec![0, 0, 0, 0, 0, 0, 0, 1, 0xff, 0, 0, 0]),
        (kind::JOIN_SESSION_REQUEST, vec![0, 0, 0, 1, 7]),
        (kind::CONNECT_REQUEST, vec![0, 0, 0, 0, 1, 2, 3, 4]),
    ];
    for (kind, body) in rows {
        assert!(decode(kind, &body).is_err(), "type {kind}, body {body:?}");
    }
    let mut frame = encode(&invitation()).unwrap();
    let port = frame.len() - 8;
    frame[port..port + 4].copy_from_slice(&65536u32.to_be_bytes());
    assert!(matches!(decode_frame(&frame), Err(WireError::Value("port"))));
    let short = encode(&invitation()).unwrap();
    assert!(matches!(decode_frame(&short[..short.len() - 4]), Err(WireError::Short(_))));
}

#[tokio::test]
async fn a_reader_reads_no_body_over_the_limit() {
    let mut stream = [head(4, 4096), vec![0; 4096]].concat();
    let e = read(&mut &stream[..]).await.unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    stream = encode(&invitation()).unwrap();
    stream.extend(encode(&Message::Pong).unwrap());
    let mut io = &stream[..];
    assert_eq!(read(&mut io).await.unwrap(), invitation());
    assert_eq!(read(&mut io).await.unwrap(), Message::Pong);
}
