//! A unit of systemd that loads one table of nftables at boot with no
//! cycle of order (`podinit-nftables.service`). The order lines are those of
//! the `nftables.service` of the nftables project: `DefaultDependencies=no`,
//! after `local-fs.target`, before `network-pre.target` (which it wants)
//! and before `shutdown.target`, with which it conflicts. It also comes
//! after `nftables.service`, whose rules can start with `flush ruleset`, so
//! the table of the program stays.
//!
//! The unit is never after `firewalld.service`: firewalld starts after
//! D-Bus, late in the boot, and an order after it ties this unit of the
//! early boot to the late boot, which can make a cycle.
//! The rules of the program change their own table alone: [`rules_ok`]
//! refuses `flush ruleset`, which would remove the rules of each other
//! program of the host.

use std::path::PathBuf;

use pod_core::Failure;

use crate::model::usage;
use crate::mount::head;
use crate::quote::{list_path_ok, systemd_word};

/// The name of the unit that the ask names.
pub const NAME: &str = "podinit-nftables";

/// The order lines of [`Nftables::render`], one each, in this order.
pub const ORDER: &[&str] = &[
    "DefaultDependencies=no",
    "After=local-fs.target nftables.service",
    "Before=network-pre.target shutdown.target",
    "Wants=network-pre.target",
    "Conflicts=shutdown.target",
];

/// One table of nftables as a unit of systemd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nftables {
    /// The name of the unit with no `.service`.
    pub name: String,
    pub mark: String,
    /// The program `nft`, by its absolute path.
    pub nft: PathBuf,
    /// The file of the rules that `nft -f` loads.
    pub rules: PathBuf,
    /// The family of the table: `inet`, `ip`, `ip6`, `arp`, `bridge` or
    /// `netdev`.
    pub family: String,
    /// The name of the table that the rules make, which a stop deletes.
    pub table: String,
}

impl Nftables {
    /// The unit [`NAME`] of the table `inet TABLE` of the file `rules`, with
    /// `/usr/sbin/nft`.
    pub fn new(mark: &str, rules: &std::path::Path, table: &str) -> Nftables {
        Nftables {
            name: NAME.to_string(),
            mark: mark.to_string(),
            nft: PathBuf::from("/usr/sbin/nft"),
            rules: rules.to_path_buf(),
            family: "inet".to_string(),
            table: table.to_string(),
        }
    }

    /// `NAME.service`.
    pub fn file_name(&self) -> String {
        format!("{}.service", self.name)
    }

    /// The text of the unit.
    pub fn render(&self) -> Result<String, Failure> {
        let fine = |s: &str, more: &[u8]| {
            !s.is_empty() && s.len() <= 200 && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
        };
        if !fine(&self.name, b"_.-@") || self.name.starts_with(['.', '-']) {
            return Err(usage(format!("the name {:?}: give 1 to 200 of A-Z a-z 0-9 _.-@", self.name)));
        }
        if !["inet", "ip", "ip6", "arp", "bridge", "netdev"].contains(&self.family.as_str()) {
            return Err(usage(format!("the family {:?}: give inet, ip, ip6, arp, bridge or netdev", self.family)));
        }
        if !fine(&self.table, b"_") {
            return Err(usage(format!("the table {:?}: give letters, digits and _ alone", self.table)));
        }
        for (what, path) in [("the program nft", &self.nft), ("the file of the rules", &self.rules)] {
            if !list_path_ok(path) {
                return Err(usage(format!("{what} {}: give an absolute path of /._-+@ and letters", path.display())));
            }
        }
        let description = format!("the nftables table {} {} of {}", self.family, self.table, self.mark);
        let mut out = head(&self.mark, &description)?;
        out.push("# No cycle at boot: no order after firewalld.service.".to_string());
        out.extend(ORDER.iter().map(|l| l.to_string()));
        let nft = systemd_word(&self.nft.display().to_string());
        let load = format!("{nft} -f {}", systemd_word(&self.rules.display().to_string()));
        out.extend([
            String::new(),
            "[Service]".to_string(),
            "Type=oneshot".to_string(),
            "RemainAfterExit=yes".to_string(),
            format!("# The rules change the table {} {} alone: no flush ruleset.", self.family, self.table),
            format!("ExecStart={load}"),
            format!("ExecReload={load}"),
            format!("ExecStop={nft} delete table {} {}", self.family, self.table),
            String::new(),
            "[Install]".to_string(),
            "WantedBy=multi-user.target".to_string(),
        ]);
        Ok(out.join("\n") + "\n")
    }
}

/// Refuse rules that hold `flush ruleset`, which removes the rules of each
/// program of the host. A comment (`#` to the end of the line) is skipped;
/// a `;` splits two commands of one line.
pub fn rules_ok(text: &str) -> Result<(), Failure> {
    for (n, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or_default();
        for command in code.split(';') {
            let words: Vec<&str> = command.split_whitespace().collect();
            if words.windows(2).any(|w| w == ["flush", "ruleset"]) {
                return Err(usage(format!(
                    "line {} of the rules: flush ruleset removes the rules of each program; flush the table of the \
                     program alone",
                    n + 1
                )));
            }
        }
    }
    Ok(())
}
