//! Streams over one simulated path, for the table of `session_pace.rs`: a
//! queue with no bound before a bottleneck, the way there and back, a far end
//! that acknowledges as `pod_session::pump` does, and an application that
//! always has bytes. The time is a count of microseconds, so a run has no
//! clock, no socket and no wait, and gives the same numbers on each host.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use pod_session::link::{ACK_EVERY, HEAD};
use pod_session::pace::Pace;
use pod_session::pump::{ACK_DELAY, CHUNK};
use tokio::time::Instant;

pub const MS: u64 = 1000;
pub const SECOND: u64 = 1_000_000;
/// The bytes of a `PING` on the link.
const PING: usize = 20;
/// A small message waits for its place in the stream each so often.
const MESSAGE_EVERY: u64 = 50 * MS;

/// A value that changes at the times given, in microseconds.
pub type Steps = Vec<(u64, u64)>;

fn at(steps: &[(u64, u64)], now: u64) -> u64 {
    steps.iter().rev().find(|(from, _)| *from <= now).map_or(0, |(_, value)| *value)
}

/// How the far end answers a `PING`.
#[derive(Debug, Clone, Copy)]
pub enum Pongs {
    /// This many microseconds late.
    Late(u64),
    /// At once until this time, then never.
    Until(u64),
}

#[derive(Debug, Clone)]
pub struct Path {
    /// The speed of the bottleneck, in Mbit/s.
    pub mbit: Steps,
    /// The round trip with no queue, in microseconds.
    pub round_trip: Steps,
    /// One `DATA` of so many is lost: it comes one round trip later, and each
    /// one behind it waits, as TCP gives them. 0: none.
    pub lost: u64,
    /// The bytes a second that the far application takes; empty: at once.
    pub reader: Steps,
    pub pongs: Pongs,
    /// The bytes of one read of the application at the sender.
    pub chunk: usize,
}

impl Path {
    pub fn new(mbit: u64, round_trip_ms: u64) -> Path {
        Path {
            mbit: vec![(0, mbit)],
            round_trip: vec![(0, round_trip_ms * MS)],
            lost: 0,
            reader: Vec::new(),
            pongs: Pongs::Late(0),
            chunk: CHUNK,
        }
    }
}

/// What bounds the bytes in flight.
#[derive(Debug)]
pub enum Rule {
    Fixed(usize),
    Paced(Box<Pace>),
}

impl Rule {
    fn window(&self) -> usize {
        match self {
            Rule::Fixed(window) => *window,
            Rule::Paced(pace) => pace.window(),
        }
    }
}

/// What happens to one stream at one time.
#[derive(Debug)]
enum What {
    Start,
    /// The application has a small message.
    Message,
    /// At the far end: a `PING`; a `DATA` up to an offset, with the times of
    /// the messages in it; the slow application took the first bytes held.
    Ping,
    Data(u64, Vec<u64>),
    Took,
    AckDue(u64),
    /// Back at the sender.
    Ack(u64),
    Pong(u64),
}

/// One stream: the sender, and the far end.
#[derive(Debug)]
pub struct Stream {
    pub rule: Rule,
    pub pings: usize,
    sent: u64,
    acked: u64,
    /// The ends of the records in flight.
    ends: VecDeque<u64>,
    messages: Vec<u64>,
    /// When the last byte reaches the far end: nothing overtakes.
    last: u64,
    arrived: u64,
    /// Records that the slow application did not take: the end, the size, and
    /// the times of the messages.
    held: VecDeque<(u64, u64, Vec<u64>)>,
    delivered: u64,
    said: u64,
    ack_due: Option<u64>,
    /// When the application had how many bytes, and each message: when it
    /// went, and how long it took.
    gave: Vec<(u64, u64)>,
    took: Vec<(u64, u64)>,
}

/// What a stream carried in a part of a run.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub mb_s: f64,
    /// The delay of a small message, one way, in milliseconds.
    pub p50: u64,
    pub p95: u64,
}

impl Stream {
    fn new(rule: Rule) -> Stream {
        Stream {
            rule,
            pings: 0,
            sent: 0,
            acked: 0,
            ends: VecDeque::new(),
            messages: Vec::new(),
            last: 0,
            arrived: 0,
            held: VecDeque::new(),
            delivered: 0,
            said: 0,
            ack_due: None,
            gave: Vec::new(),
            took: Vec::new(),
        }
    }

    /// The bytes that the application had at `time`.
    fn had(&self, time: u64) -> u64 {
        let after = self.gave.partition_point(|(at, _)| *at <= time);
        after.checked_sub(1).map_or(0, |last| self.gave[last].1)
    }

    /// When the application had `bytes`.
    pub fn done(&self, bytes: u64) -> Option<u64> {
        self.gave.iter().find(|(_, had)| *had >= bytes).map(|(at, _)| *at)
    }

    /// The longest delay in ms of a message that went before the second `end`.
    pub fn worst(&self, end: f64) -> u64 {
        let before = self.took.iter().filter(|(at, _)| (*at as f64) < end * SECOND as f64);
        before.map(|(_, took)| took / MS).max().unwrap_or(u64::MAX)
    }

    /// From the second `from` to the second `to`; the messages are those that
    /// went in it.
    pub fn seen(&self, from: f64, to: f64) -> Seen {
        let (from, to) = ((from * SECOND as f64) as u64, (to * SECOND as f64) as u64);
        let bytes = self.had(to) - self.had(from);
        let went = |(at, _): &&(u64, u64)| (from..=to).contains(at);
        let mut delays: Vec<u64> = self.took.iter().filter(went).map(|(_, took)| *took).collect();
        delays.sort_unstable();
        let part = |of: usize| delays.get(delays.len() * of / 100).map_or(u64::MAX, |took| took / MS);
        Seen { mb_s: bytes as f64 / (to - from) as f64, p50: part(50), p95: part(95) }
    }
}

struct Run<'a> {
    path: &'a Path,
    streams: Vec<Stream>,
    events: BTreeMap<(u64, u64), (usize, What)>,
    count: u64,
    /// Until when the bottleneck is busy.
    busy: u64,
    random: u64,
    born: Instant,
}

/// Carry `rules`, a stream each, over `path` for `seconds`. A stream starts
/// `apart` microseconds after the one before it. The first one has the small
/// messages.
pub fn carry(path: &Path, rules: Vec<Rule>, apart: u64, seconds: u64) -> Vec<Stream> {
    let streams: Vec<Stream> = rules.into_iter().map(Stream::new).collect();
    let mut run = Run {
        path,
        streams,
        events: BTreeMap::new(),
        count: 0,
        busy: 0,
        random: 0x9e37_79b9_7f4a_7c15,
        born: Instant::now(),
    };
    for i in 0..run.streams.len() {
        run.add(i as u64 * apart, i, What::Start);
    }
    for n in 0..seconds * SECOND / MESSAGE_EVERY {
        run.add(n * MESSAGE_EVERY + 1, 0, What::Message);
    }
    while let Some(((now, _), (i, what))) = run.events.pop_first() {
        if now > seconds * SECOND {
            break;
        }
        run.step(now, i, what);
    }
    run.streams
}

impl Run<'_> {
    fn add(&mut self, time: u64, stream: usize, what: What) {
        self.count += 1;
        self.events.insert((time, self.count), (stream, what));
    }

    /// The time from one end to the other at `now`.
    fn way(&self, now: u64) -> u64 {
        at(&self.path.round_trip, now) / 2
    }

    fn step(&mut self, now: u64, i: usize, what: What) {
        match what {
            What::Start => self.send(now, i),
            What::Message => {
                self.streams[i].messages.push(now);
                self.send(now, i);
            }
            What::Ping => {
                let late = match self.path.pongs {
                    Pongs::Late(late) => late,
                    Pongs::Until(end) if now < end => 0,
                    Pongs::Until(_) => return,
                };
                let what = What::Pong(self.streams[i].delivered);
                self.add(now + late + self.way(now), i, what);
            }
            What::Data(end, messages) if self.path.reader.is_empty() => self.deliver(now, i, end, messages),
            What::Data(end, messages) => {
                let stream = &mut self.streams[i];
                let size = end - std::mem::replace(&mut stream.arrived, end);
                let idle = stream.held.is_empty();
                stream.held.push_back((end, size, messages));
                if idle {
                    self.read(now, i);
                }
            }
            What::Took => {
                if let Some((end, _, messages)) = self.streams[i].held.pop_front() {
                    self.deliver(now, i, end, messages);
                    self.read(now, i);
                }
            }
            What::AckDue(at) => {
                if self.streams[i].ack_due == Some(at) {
                    self.acknowledge(now, i);
                }
            }
            What::Ack(offset) => self.heard(now, i, offset, false),
            What::Pong(offset) => self.heard(now, i, offset, true),
        }
    }

    /// The slow application starts to take the first record held.
    fn read(&mut self, now: u64, i: usize) {
        if let Some((_, size, _)) = self.streams[i].held.front() {
            let took = size * SECOND / at(&self.path.reader, now).max(1);
            self.add(now + took, i, What::Took);
        }
    }

    /// The far application has each byte up to `end`.
    fn deliver(&mut self, now: u64, i: usize, end: u64, messages: Vec<u64>) {
        let stream = &mut self.streams[i];
        stream.delivered = end;
        stream.gave.push((now, end));
        stream.took.extend(messages.into_iter().map(|went| (went, now - went)));
        if end - stream.said >= ACK_EVERY - 2 * HEAD as u64 {
            self.acknowledge(now, i);
        } else if stream.ack_due.is_none() {
            let due = now + ACK_DELAY.as_micros() as u64;
            stream.ack_due = Some(due);
            self.add(due, i, What::AckDue(due));
        }
    }

    fn acknowledge(&mut self, now: u64, i: usize) {
        let stream = &mut self.streams[i];
        stream.ack_due = None;
        stream.said = stream.delivered;
        let what = What::Ack(stream.said);
        self.add(now + self.way(now), i, what);
    }

    /// The sender hears that the far end has each byte below `offset`.
    fn heard(&mut self, now: u64, i: usize, offset: u64, answered: bool) {
        let time = self.born + Duration::from_micros(now);
        let stream = &mut self.streams[i];
        stream.acked = stream.acked.max(offset);
        while stream.ends.front().is_some_and(|end| *end <= stream.acked) {
            stream.ends.pop_front();
        }
        if let Rule::Paced(pace) = &mut stream.rule
            && pace.acknowledged(time, offset, answered)
        {
            self.ping(now, i);
        }
        self.send(now, i);
    }

    fn ping(&mut self, now: u64, i: usize) {
        self.streams[i].pings += 1;
        self.write(now, i, PING, What::Ping);
    }

    /// Send what the window lets go.
    fn send(&mut self, now: u64, i: usize) {
        let time = self.born + Duration::from_micros(now);
        loop {
            let stream = &mut self.streams[i];
            let in_flight = (stream.sent - stream.acked) as usize + (stream.ends.len() + 1) * HEAD;
            let mut size = stream.rule.window().saturating_sub(in_flight).min(self.path.chunk);
            if size == 0 && stream.sent == stream.acked {
                size = 1;
            }
            if size == 0 {
                return;
            }
            let (before, end) = (stream.sent, stream.sent + size as u64);
            let (acked, full) = (stream.acked, size == CHUNK);
            stream.sent = end;
            stream.ends.push_back(end);
            let messages = std::mem::take(&mut stream.messages);
            if let Rule::Paced(pace) = &mut stream.rule
                && pace.sending(time, (before, end), acked, full)
            {
                self.ping(now, i);
            }
            self.write(now, i, size + HEAD, What::Data(end, messages));
        }
    }

    /// `size` bytes go into the queue before the bottleneck.
    fn write(&mut self, now: u64, i: usize, size: usize, what: What) {
        let begin = now.max(self.busy);
        self.busy = begin + size as u64 * 8 / at(&self.path.mbit, begin).max(1) + 1;
        let mut arrives = self.busy + self.way(now);
        if self.path.lost > 0 && matches!(what, What::Data(..)) && self.random().is_multiple_of(self.path.lost) {
            arrives += at(&self.path.round_trip, now);
        }
        let stream = &mut self.streams[i];
        arrives = arrives.max(stream.last);
        stream.last = arrives;
        self.add(arrives, i, what);
    }

    fn random(&mut self) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random
    }
}
