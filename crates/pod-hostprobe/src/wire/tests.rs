use super::*;

#[test]
fn the_word_of_each_kind() {
    assert_eq!((Kind::Tun.word(), Kind::Veth.word()), ("tun", "veth"));
}

#[test]
fn tunsetiff_is_the_write_of_an_int() {
    // On x86_64, arm and the others of the generic encoding.
    #[cfg(target_arch = "x86_64")]
    assert_eq!(TUNSETIFF, 0x4004_54ca);
    assert_eq!(TUNSETIFF & 0xffff, 0x54ca);
}

#[test]
fn the_newlink_request_has_its_length_first() {
    let msg = newlink_request("a0", "b0", 1500);
    assert_eq!(u32::from_ne_bytes(msg[0..4].try_into().unwrap()) as usize, msg.len());
    assert_eq!(msg.len() % 4, 0);
}

#[test]
fn an_acknowledgement_gives_its_code() {
    let mut ack = vec![0u8; 20];
    ack[4..6].copy_from_slice(&2u16.to_ne_bytes());
    ack[16..20].copy_from_slice(&(-1i32).to_ne_bytes());
    assert_eq!(netlink_error(&ack), Some(-1));
    assert_eq!(netlink_error(&ack[..19]), None);
}
