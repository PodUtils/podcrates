//! The addresses of the host, read again while the guard runs.
//!
//! The host gets and loses addresses while a guest runs (DHCP, a new bridge,
//! IPv6 privacy addresses). A set that the caller reads one time at the
//! start does not hold an address that comes later, and the guard then
//! passes a packet to it. [`HostWatch`] reads the set again when it is older
//! than its interval.

use std::io;
use std::time::{Duration, Instant};

use super::{HostAddrs, Options, Verdict, verdict};

/// The addresses of the host and the function that reads them.
pub struct HostWatch<F> {
    read: F,
    every: Duration,
    at: Instant,
    addrs: HostAddrs,
}

impl<F: FnMut() -> io::Result<HostAddrs>> HostWatch<F> {
    /// Read the addresses one time. An error stops the start: a guard with
    /// no addresses of the host passes the packets to them.
    pub fn new(every: Duration, mut read: F) -> io::Result<HostWatch<F>> {
        let addrs = read()?;
        Ok(HostWatch { read, every, at: Instant::now(), addrs })
    }

    /// The addresses, read again when the last read is older than the
    /// interval. A read that fails keeps the last addresses.
    pub fn addrs(&mut self) -> &HostAddrs {
        if self.at.elapsed() >= self.every {
            if let Ok(addrs) = (self.read)() {
                self.addrs = addrs;
            }
            self.at = Instant::now();
        }
        &self.addrs
    }

    /// The verdict on one Ethernet frame with the current addresses.
    pub fn verdict(&mut self, frame: &[u8], options: &Options) -> Verdict {
        if options.open_host {
            return Verdict::Pass;
        }
        verdict(frame, self.addrs(), options)
    }
}
