//! The `rotational` flag of each disk.
//!
//! QEMU gives a virtio disk with `rotational` 1 where the host image is on
//! a spinning disk or where its configuration says so, also for an SSD. A
//! reader that picks a scheduler or a read-ahead from the flag takes the
//! virtio case apart ([`Disk::rota_override`]).

use super::{Row, text};
use std::path::Path;

/// A block device with a `queue/rotational` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// The name under `/sys/block`, for example `vda`.
    pub name: String,
    /// The flag: `None` where the file holds neither `0` nor `1`.
    pub rotational: Option<bool>,
    /// The device is a virtio disk: its `device` link names a virtio
    /// device, or its name starts with `vd`.
    pub virtio: bool,
}

impl Disk {
    /// A virtio disk that says `rotational`: a QEMU setting can force it,
    /// so the flag is not a fact about the medium.
    pub fn rota_override(&self) -> bool {
        self.virtio && self.rotational == Some(true)
    }

    pub(super) fn read_all(sys: &Path) -> Vec<Disk> {
        let Ok(rd) = std::fs::read_dir(sys.join("block")) else {
            return Vec::new();
        };
        let mut disks: Vec<Disk> = rd
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_string();
                let flag = text(&e.path().join("queue/rotational"))?;
                let virtio = name.starts_with("vd")
                    || std::fs::read_link(e.path().join("device"))
                        .is_ok_and(|l| l.to_string_lossy().contains("virtio"));
                let rotational = match flag.as_str() {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                };
                Some(Disk { name, rotational, virtio })
            })
            .collect();
        disks.sort_by(|a, b| a.name.cmp(&b.name));
        disks
    }

    pub(super) fn row(&self) -> Row {
        let mut v = match self.rotational {
            Some(true) => "rotational",
            Some(false) => "not rotational",
            None => "not read",
        }
        .to_string();
        if self.virtio {
            v.push_str(", virtio");
        }
        if self.rota_override() {
            v.push_str(" (the flag can be a QEMU setting)");
        }
        Row::new(format!("disk.{}.rotational", self.name), v, format!("/sys/block/{}/queue/rotational", self.name))
    }
}
