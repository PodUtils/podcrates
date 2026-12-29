//! A system with no pass of a listener has no supervisor.

use pod_core::{Class, Failure, Stage};

use super::args::{Flags, Given};
use super::replace::{Handing, Old};

/// The supervisor, which is never there.
pub enum Supervisor {}

impl Supervisor {
    pub fn at_input() -> Result<Supervisor, Failure> {
        Err(unsupported())
    }

    pub fn pid(&self) -> u32 {
        match *self {}
    }

    pub fn start(&self) -> Result<(u32, Option<(std::net::TcpListener, Old)>), Failure> {
        match *self {}
    }

    pub fn holds(&self, _handing: &Handing) {
        match *self {}
    }

    pub fn released(&self) {
        match *self {}
    }

    pub fn left(&self) {
        match *self {}
    }
}

fn unsupported() -> Failure {
    Failure::new(Stage::Host, Class::Usage, "this system has no --supervise")
}

pub fn run(_flags: &Flags, _given: Given) -> Result<i32, Failure> {
    Err(unsupported())
}
