use super::*;

// One pass of the reactor over smoltcp: the packets that came in, the packets
// that go out, and the time of the next pass.

/// The time between two looks at the time limits while the link has no room.
const FULL_TICK: Duration = Duration::from_millis(100);

/// The most packets that a pass takes in before it sends and serves the sockets:
/// a link that is faster than the stack does not hold the reactor. As many as
/// the inbound queue of a link holds: with less, the pump fills that queue while
/// the reactor waits for its turn, and the queue drops what comes.
pub(super) const MOST_PACKETS: usize = crate::device::LINK_INBOUND;

impl Core {
    /// `Interface::poll`, one inbound packet at a time. The reactor reads the
    /// head of each packet first: a SYN finds a free listen socket of its
    /// listener, so a burst to one port gets no RST (`Core::admit_syn`); a
    /// datagram goes from smoltcp to its socket's backlog at once
    /// (`Core::after_ingress`).
    ///
    /// It takes at most [`MOST_PACKETS`], then sends. A panic in smoltcp takes one
    /// packet or one socket with it, and the pass goes on (`Core::caught`).
    pub(super) fn poll_iface(&mut self) {
        let now = self.clock.now();
        let _ = self.caught(Work::Timer, |iface, _, _| iface.poll_maintenance(now));
        let mut taken = 0;
        self.more = false;
        while self.net.broken.is_none() {
            if taken == MOST_PACKETS {
                self.more = true;
                break;
            }
            taken += 1;
            let Some((head, work)) = self.inbound.peek(|packet| (Head::parse(packet), Work::packet(packet))) else {
                break;
            };
            if !self.admit_head(head) {
                continue;
            }
            let ingress = self.caught(work, |iface, device, sockets| iface.poll_ingress_single(now, device, sockets));
            match ingress {
                Some(PollIngressSingleResult::None) => break,
                Some(_) => self.after_ingress(head),
                None => {}
            }
        }
        self.poll_egress();
    }

    /// Send what the sockets have. The reactor calls it after the service of the
    /// sockets, and it takes no packet in: what a packet brings after the service
    /// would wait for the next tick.
    pub(super) fn poll_egress(&mut self) {
        let now = self.clock.now();
        while self.net.broken.is_none() {
            let egress = self.caught(Work::Send, |iface, device, sockets| {
                device.start_pass();
                iface.poll_egress(now, device, sockets)
            });
            if egress == Some(PollResult::None) {
                break;
            }
        }
    }

    /// True when the next pass has work that no event tells: packets behind
    /// [`MOST_PACKETS`], or a datagram of an app that found the send buffer full
    /// before the link took all of it.
    pub(super) fn goes_on(&self) -> bool {
        let waits =
            |conn: &UdpConn| conn.pending.is_some() && self.sockets.get::<udp::Socket>(conn.handle).send_queue() == 0;
        self.more || self.udp.values().any(waits)
    }

    pub(super) fn next_delay(&mut self) -> Option<Duration> {
        // Each socket that has something to send asks for a pass at once. With no
        // room, that is a loop: wait for room, and look at the time limits.
        if self.device.no_room() {
            return Some(FULL_TICK.min(self.config.max_poll_interval));
        }
        let now = self.clock.now();
        while self.net.broken.is_none() {
            let delay = self.caught(Work::Timer, |iface, _, sockets| {
                let delay = iface.poll_delay(now, sockets);
                #[cfg(test)]
                planted::timer();
                delay
            });
            if let Some(delay) = delay {
                return delay
                    .map(|delay| Duration::from_millis(delay.total_millis()).min(self.config.max_poll_interval));
            }
        }
        None
    }
}
