//! The addresses of an answer for a cache, and the time that they stay
//! valid: the records of the name and of its CNAME chain alone, and the
//! negative TTL of an answer with no address (RFC 2308, section 5).

use std::net::IpAddr;

use super::{CNAME, CUT, HEADER, IN, SOA, address, read_name, records_kept};

/// The TC bit of the third byte of a DNS header (RFC 1035, section 4.1.1).
const TC_BIT: u8 = 0x02;

/// The most CNAME links that [`addrs_with_ttl`] follows; a longer chain
/// is no answer.
pub const MAX_CNAMES: usize = 8;

/// One record of a section: its owner, type, class, TTL, and where its
/// data is.
struct Record {
    owner: String,
    kind: u16,
    class: u16,
    ttl: u32,
    start: usize,
    len: usize,
}

/// The records of the section of `count` records at `at`, and the offset
/// after them.
fn section(msg: &[u8], mut at: usize, count: u16) -> Result<(Vec<Record>, usize), String> {
    // The count of the header is not trusted for the size: the vector grows
    // with each record that the bytes hold.
    let mut records = Vec::new();
    for _ in 0..count {
        let (owner, end) = read_name(msg, at)?;
        let fixed = msg.get(end..end + 10).ok_or(CUT)?;
        let number = |i: usize| u16::from_be_bytes([fixed[i], fixed[i + 1]]);
        let ttl = u32::from_be_bytes([fixed[4], fixed[5], fixed[6], fixed[7]]);
        let (start, len) = (end + 10, usize::from(number(8)));
        if msg.len() - start < len {
            return Err(CUT.into());
        }
        records.push(Record { owner, kind: number(0), class: number(2), ttl, start, len });
        at = start + len;
    }
    Ok((records, at))
}

/// The name of the data of a CNAME record: exactly the data, no more.
fn cname_target(msg: &[u8], record: &Record) -> Result<String, String> {
    let (target, end) = read_name(msg, record.start)?;
    if end != record.start + record.len {
        return Err("the data of a CNAME record is not one name".into());
    }
    Ok(target)
}

/// Whether the zone `zone` holds the name `name`: the same name, or a name
/// under it at a dot; the root holds each name.
fn encloses(zone: &str, name: &str) -> bool {
    zone.is_empty() || name == zone || name.strip_suffix(zone).is_some_and(|head| head.ends_with('.'))
}

/// The negative TTL of an SOA record of the authority section: the
/// smaller of its TTL and its MINIMUM field.
fn negative_ttl(msg: &[u8], record: &Record) -> Option<u32> {
    let (_, mname) = read_name(msg, record.start).ok()?;
    let (_, rname) = read_name(msg, mname).ok()?;
    if rname + 20 != record.start + record.len {
        return None;
    }
    let minimum = u32::from_be_bytes(msg.get(rname + 16..rname + 20)?.try_into().ok()?);
    Some(record.ttl.min(minimum))
}

/// The addresses of `name` in an answer to the question of `kind` (A or
/// AAAA), for a cache, and the seconds that the answer stays valid.
///
/// The answer has one question, for `name`, `kind` and class IN. The
/// addresses are the records of class IN of `name`, or of the end of its
/// CNAME chain (at most [`MAX_CNAMES`] links; a longer chain or a loop is
/// an error); an address of another owner is left out. The time is the
/// shortest TTL of the chain and of the addresses. With no address, the
/// time is the negative TTL of the SOA record of the authority section,
/// limited by the chain; with no SOA record, there is no time.
pub fn addrs_with_ttl(msg: &[u8], name: &str, kind: u16) -> Result<(Vec<IpAddr>, Option<u32>), String> {
    // The question first: one question, of `name`, `kind` and class IN;
    // then the TC bit; then the header and the status.
    let header = msg.get(..HEADER).ok_or("not a DNS message: shorter than its header")?;
    let word = |at: usize| u16::from_be_bytes([msg[at], msg[at + 1]]);
    if word(4) != 1 {
        return Err("the answer does not have one question".into());
    }
    let (asked, end) = read_name(msg, HEADER)?;
    let fixed = msg.get(end..end + 4).ok_or(CUT)?;
    let (asked_kind, asked_class) =
        (u16::from_be_bytes([fixed[0], fixed[1]]), u16::from_be_bytes([fixed[2], fixed[3]]));
    let wanted = name.trim_end_matches('.').to_ascii_lowercase();
    if asked != wanted || asked_kind != kind || asked_class != IN {
        return Err(format!("the answer is for another question ({asked} type {asked_kind} class {asked_class})"));
    }
    if header[2] & TC_BIT != 0 {
        return Err("a truncated answer".into());
    }
    records_kept(msg, name, kind)?;
    let (answer, after) = section(msg, end + 4, word(6))?;
    let mut shortest: Option<u32> = None;
    let mut keep = |ttl: u32| shortest = Some(shortest.map_or(ttl, |s: u32| s.min(ttl)));
    let mut owner = wanted;
    let mut seen = vec![owner.clone()];
    let cname_of = |owner: &str| answer.iter().find(|r| r.owner == owner && r.kind == CNAME && r.class == IN);
    while let Some(link) = cname_of(&owner) {
        if seen.len() > MAX_CNAMES {
            return Err(format!("the CNAME chain of {name} is longer than {MAX_CNAMES} links"));
        }
        keep(link.ttl);
        owner = cname_target(msg, link)?;
        if seen.contains(&owner) {
            return Err(format!("the CNAME chain of {name} is a loop"));
        }
        seen.push(owner.clone());
    }
    let mut ips = Vec::new();
    for record in answer.iter().filter(|r| r.owner == owner && r.kind == kind && r.class == IN) {
        let Some(ip) = address(kind, &msg[record.start..record.start + record.len]) else {
            return Err(format!("an address record of {owner} has {} bytes", record.len));
        };
        ips.push(ip);
        keep(record.ttl);
    }
    if !ips.is_empty() {
        return Ok((ips, shortest));
    }
    let (authority, _) = section(msg, after, word(8))?;
    // Only the SOA record of a zone that holds the end of the chain.
    let negative = authority
        .iter()
        .filter(|r| r.kind == SOA && r.class == IN && encloses(&r.owner, &owner))
        .find_map(|r| negative_ttl(msg, r));
    Ok((ips, negative.map(|n| shortest.map_or(n, |s| s.min(n)))))
}

#[cfg(test)]
mod tests;
