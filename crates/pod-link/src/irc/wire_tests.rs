use super::*;

#[test]
fn a_line_gives_its_source_its_command_and_its_parameters() {
    let line = parse("@time=1 :irc.test 005 nick NETWORK=Test CASEMAPPING=ascii :are supported\r\n").unwrap();
    assert_eq!(line.source.as_deref(), Some("irc.test"));
    assert_eq!(line.command, "005");
    assert_eq!(line.params, ["nick", "NETWORK=Test", "CASEMAPPING=ascii", "are supported"]);
    let ping = parse("ping :abc def").unwrap();
    assert_eq!((ping.source, ping.command.as_str(), ping.params), (None, "PING", vec!["abc def".to_string()]));
    assert_eq!(parse(":only-a-source"), None);
    assert_eq!(parse(""), None);
    let relayed = parse(":alice!u@h PRIVMSG #c :x").unwrap();
    assert_eq!(relayed.nick(), Some("alice"));
}

#[test]
fn a_nick_and_a_channel_follow_rfc_2812() {
    // (value, is a nick, is a channel)
    let rows: &[(&str, bool, bool)] = &[
        ("alice", true, false),
        ("[x]-1", true, false),
        ("1abc", false, false),
        ("", false, false),
        ("a b", false, false),
        ("#chan", false, true),
        ("&local", false, true),
        ("#", false, false),
        ("#a,b", false, false),
        ("#a b", false, false),
        ("#a\x07", false, false),
        ("#a\r\nQUIT", false, false),
        ("chan", true, false),
    ];
    for (value, nick, channel) in rows {
        assert_eq!(check_nick(value).is_ok(), *nick, "nick {value:?}");
        assert_eq!(check_channel(value).is_ok(), *channel, "channel {value:?}");
    }
    assert!(check_nick(&"a".repeat(NICK_MAX)).is_ok());
    assert!(check_nick(&"a".repeat(NICK_MAX + 1)).is_err());
    assert!(check_channel(&format!("#{}", "c".repeat(CHANNEL_MAX - 1))).is_ok());
    assert!(check_channel(&format!("#{}", "c".repeat(CHANNEL_MAX))).is_err());
}

#[test]
fn the_registration_sends_nick_user_and_join() {
    assert_eq!(registration("alice", "#road").unwrap(), "NICK alice\r\nUSER alice 0 * :alice\r\nJOIN #road\r\n");
    assert!(registration("alice", "#road\r\nPRIVMSG #x :y").is_err(), "no injected line");
    assert!(registration("al ice", "#road").is_err());
    assert_eq!(pong("tok en").unwrap(), "PONG :tok en\r\n");
    assert!(pong("a\r\nQUIT").is_err());
    assert!(matches!(pong(&"t".repeat(LINE_MAX)), Err(WireError::Long { .. })));
}

#[test]
fn a_chunk_goes_and_comes_back_whole() {
    for len in [0, 1, 2, 3, 239, CHUNK] {
        let payload: Vec<u8> = (0..len).map(|i| (i * 7 + len) as u8).collect();
        let text = data("#road", 7, 0xfffe_0001, &payload).unwrap();
        let line = parse(&format!(":bob!u@host {text}")).unwrap();
        let got = frame(&line).unwrap().unwrap();
        let want = Frame::Data {
            sender: Some("bob".into()),
            channel: "#road".into(),
            stream: 7,
            seq: 0xfffe_0001,
            payload: payload.clone(),
        };
        assert_eq!(got, want, "a chunk of {len} bytes");
    }
    let end = parse(&eof("#road", 9).unwrap()).unwrap();
    assert_eq!(frame(&end).unwrap(), Some(Frame::Eof { sender: None, channel: "#road".into(), stream: 9 }));
}

#[test]
fn each_data_line_with_the_longest_channel_fits_with_a_prefix() {
    let channel = format!("#{}", "c".repeat(CHANNEL_MAX - 1));
    let line = data(&channel, u32::MAX, u32::MAX, &[0xff; CHUNK]).unwrap();
    // The server adds `:NICK!USER@HOST ` to a relayed line: 108 bytes stay.
    assert!(line.len() + 108 <= LINE_MAX, "a data line of {} bytes", line.len());
    assert!(data("#road", 1, 1, &[0; CHUNK + 1]).is_err(), "a chunk over the limit");
}

#[test]
fn a_line_that_is_not_a_frame_gives_none() {
    for text in [":s 001 n :welcome", ":a!u@h PRIVMSG #c :hello", ":a!u@h NOTICE #c :PN1:00000001:EOF", "PRIVMSG #c"] {
        assert_eq!(frame(&parse(text).unwrap()).unwrap(), None, "{text}");
    }
}

#[test]
fn a_malformed_or_oversized_frame_is_an_error() {
    let over = "QUJD".repeat(CHUNK / 3 + 1);
    let rows = [
        "PRIVMSG #c :PN1:".to_string(),
        "PRIVMSG #c :PN1:0000000g:EOF".to_string(),
        "PRIVMSG #c :PN1:1:EOF".to_string(),
        "PRIVMSG #c :PN1:00000001:00000002".to_string(),
        "PRIVMSG #c :PN1:00000001:0000002:QUJD".to_string(),
        "PRIVMSG #c :PN1:00000001:00000002:Q!JD".to_string(),
        "PRIVMSG #c :PN1:00000001:00000002:QUJ".to_string(),
        format!("PRIVMSG #c :PN1:00000001:00000002:{over}"),
    ];
    for text in &rows {
        assert!(matches!(frame(&parse(text).unwrap()), Err(WireError::Frame(_))), "{text}");
    }
}

#[test]
fn only_a_numeric_of_400_to_599_is_a_refusal() {
    assert!(is_refusal("433") && is_refusal("465") && is_refusal("599"));
    assert!(!is_refusal("001") && !is_refusal("376") && !is_refusal("600") && !is_refusal("NOTICE"));
}
