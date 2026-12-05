//! The sockets of the boxes of a host (T-1665): the control adds a box, and
//! the broker mints its token, loads its job, makes its directory and binds
//! its egress socket there. Each connection on that socket is the job of
//! the box, with no token ([`Broker::serve_unix_job`]). A drop of the job,
//! its TTL or a remove ends the socket and removes the directory.
//!
//! ```text
//! ROOT/ID/egress.sock    the egress of the box (mode of BoxSettings::mode)
//! ROOT/ID/gateway.sock   kept for the inference gateway (T-3080): not bound
//! ```
//!
//! The secrets of the box come from the host ([`BoxSettings::secrets`],
//! for example the files of `LoadCredential=`): the caller of the control
//! names a secret in the policy and never sees its value.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use pod_core::entropy::{Entropy, OsEntropy};
use pod_core::{Class, Failure, Stage};

use crate::audit::Line;
use crate::broker::Broker;
use crate::credentials::Secrets;
use crate::jobs::{Load, Token};
use crate::policy::{Mode, Policy};

/// The longest path of a socket of a box: `sun_path` holds 108 bytes on
/// Linux and 104 on the BSDs and macOS, and the ask keeps a margin.
pub const SOCKET_PATH_MOST: usize = 100;
/// The leaf of the egress socket of a box.
pub const EGRESS: &str = "egress.sock";
/// The leaf of the gateway socket of a box: the length check keeps room
/// for it.
pub const GATEWAY: &str = "gateway.sock";
/// The longest box id.
pub const BOX_ID_MOST: usize = 32;

/// Where and how the broker makes the sockets of the boxes.
#[derive(Debug, Clone)]
pub struct BoxSettings {
    /// The directory of the boxes, for example `/run/pod-gateway/boxes`. The
    /// host makes it; the broker makes `ROOT/ID` in it.
    pub root: PathBuf,
    /// The mode of each socket: 0660, so the group of the broker
    /// (`Group=pod-egress`) connects.
    pub mode: u32,
    /// The mode of the directory of a box: 0750.
    pub dir_mode: u32,
    /// The secrets of the host, by name. A box gets each secret that a
    /// credential of its policy names, and no other.
    pub secrets: Secrets,
}

impl BoxSettings {
    pub fn new(root: impl Into<PathBuf>) -> BoxSettings {
        BoxSettings { root: root.into(), mode: 0o660, dir_mode: 0o750, secrets: Secrets::new() }
    }
}

/// A box to add: its id, the TTL of its job, its policy, and the uid of the
/// caller that owns it (the uid of `SO_PEERCRED`).
#[derive(Debug, Clone)]
pub struct BoxAdd {
    pub id: String,
    pub ttl: Duration,
    pub policy: Policy,
    pub owner: Option<u32>,
}

/// A box that the broker added.
#[derive(Debug, Clone)]
pub struct BoxInfo {
    pub id: String,
    /// The job of the box: `box:ID`.
    pub job: String,
    /// The token that the broker minted: 32 random bytes in base64url. The
    /// egress socket does not need it; a listener of all jobs takes it.
    pub token: Token,
    pub egress: PathBuf,
    pub mode: Mode,
    pub rules: usize,
    pub expires_in: Duration,
    /// The certificate of the CA of the box as PEM, when its policy has a
    /// credential or a path rule.
    pub ca_pem: Option<String>,
}

struct Held {
    generation: u64,
    owner: Option<u32>,
    dir: PathBuf,
}

/// The boxes of a broker, by id.
#[derive(Default)]
pub(crate) struct Table {
    by_id: HashMap<String, Held>,
    generation: u64,
}

pub(crate) type Boxes = Mutex<Table>;

/// A box id: 1 to [`BOX_ID_MOST`] of `A-Z a-z 0-9 _ -`. No `.` and no
/// `/`: the id is a name of a directory.
pub fn check_box_id(id: &str) -> Result<(), String> {
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if id.is_empty() || id.len() > BOX_ID_MOST || !id.chars().all(fine) {
        return Err(format!(
            "{:?} is not a box id (1 to {BOX_ID_MOST} of A-Z a-z 0-9 _ -)",
            pod_core::text::one_line(id)
        ));
    }
    Ok(())
}

/// The job of the box `id`.
pub fn job_of(id: &str) -> String {
    format!("box:{id}")
}

fn usage(words: impl Into<String>) -> Failure {
    Failure::new(Stage::Proxy, Class::Usage, words.into())
}

fn host(words: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Unavailable, words.into())
}

/// A new token: 32 bytes of the random source of the system.
fn mint() -> Result<Token, Failure> {
    let mut bytes = zeroize::Zeroizing::new([0u8; 32]);
    OsEntropy.fill(&mut bytes[..]).map_err(|_| host("the random source of the system failed"))?;
    Ok(Token::new(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes[..])))
}

/// Remove the sockets and the directory of a box. A missing file is no
/// error.
fn remove_files(dir: &Path) {
    for leaf in [EGRESS, GATEWAY] {
        let _ = std::fs::remove_file(dir.join(leaf));
    }
    let _ = std::fs::remove_dir(dir);
}

/// Make the directory of a box with `mode`. A directory that is there must
/// be a directory of this user, not a link: a stale one of an earlier run.
fn make_dir(dir: &Path, mode: u32) -> Result<(), Failure> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let shown = dir.display();
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(dir).map_err(|e| host(format!("{shown}: {e}")))?;
            if !meta.file_type().is_dir() || meta.uid() != pod_core::files::euid() {
                return Err(host(format!("{shown} is there and is not a directory of the broker")));
            }
        }
        Err(e) => return Err(host(format!("{shown}: {e}"))),
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).map_err(|e| host(format!("{shown}: {e}")))
}

impl Broker {
    /// The sockets of the boxes under [`BoxSettings::root`]
    /// ([`Broker::add_box`]).
    pub fn with_boxes(mut self, settings: BoxSettings) -> Broker {
        self.box_settings = Some(settings);
        self
    }

    /// Add the box `add`: mint its token, load its job `box:ID`, make
    /// `ROOT/ID` and serve its egress socket there. A box of the same id
    /// that is live is refused. Call it inside a runtime of tokio.
    pub fn add_box(self: &Arc<Self>, add: BoxAdd) -> Result<BoxInfo, Failure> {
        let settings = self.box_settings.as_ref().ok_or_else(|| usage("the broker has no box directory"))?;
        check_box_id(&add.id).map_err(usage)?;
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| host("no runtime of tokio runs"))?;
        let dir = settings.root.join(&add.id);
        let egress = dir.join(EGRESS);
        let longest = dir.join(GATEWAY).as_os_str().len();
        if longest > SOCKET_PATH_MOST {
            return Err(usage(format!(
                "the socket path of the box is {longest} bytes, more than {SOCKET_PATH_MOST}: give a shorter root or id"
            )));
        }
        let job = job_of(&add.id);
        let mut table = self.boxes.lock().unwrap_or_else(|e| e.into_inner());
        if table.by_id.contains_key(&add.id) {
            if self.jobs.lease_of(&job).is_some() {
                return Err(usage(format!("the box {} is there: remove it first", add.id)));
            }
            // The job ended and its listener did not clean up yet.
            table.by_id.remove(&add.id);
            remove_files(&dir);
        }
        let names: Vec<&str> = add.policy.credentials.iter().map(|c| c.secret.as_str()).collect();
        let secrets = settings.secrets.only(&names);
        let token = mint()?;
        let load = Load { job: job.clone(), token: token.clone(), ttl: add.ttl, policy: add.policy, secrets };
        let info = self.load(load)?;
        let bound = make_dir(&dir, settings.dir_mode).and_then(|()| {
            let _entered = runtime.enter();
            crate::broker::bind_unix(&egress, settings.mode).map_err(|e| host(format!("{}: {e}", egress.display())))
        });
        let listener = match bound {
            Ok(listener) => listener,
            Err(e) => {
                self.drop_job(&job);
                remove_files(&dir);
                return Err(e);
            }
        };
        table.generation += 1;
        let generation = table.generation;
        table.by_id.insert(add.id.clone(), Held { generation, owner: add.owner, dir: dir.clone() });
        drop(table);
        let (broker, id, served) = (self.clone(), add.id.clone(), job.clone());
        runtime.spawn(async move {
            if let Err(e) = broker.clone().serve_unix_job(served, listener).await {
                tracing::debug!(error = %e, "the egress socket of a box failed");
            }
            broker.box_ended(&id, generation);
        });
        let mut line = Line::new("info", "broker.box.add");
        line.set("box", add.id.as_str()).set("job", job.as_str());
        if let Some(uid) = add.owner {
            line.set("uid", uid);
        }
        self.audit.line(&line);
        Ok(BoxInfo {
            id: add.id,
            job,
            token,
            egress,
            mode: info.mode,
            rules: info.rules,
            expires_in: info.expires_in,
            ca_pem: info.ca_pem,
        })
    }

    /// Remove the box `id`: its job ends with each connection, and its
    /// directory goes. `caller` is the uid of the caller: a box of another
    /// uid is refused, unless the caller is the user of the broker. Whether
    /// the box was there.
    pub fn remove_box(&self, id: &str, caller: Option<u32>) -> Result<bool, Failure> {
        check_box_id(id).map_err(usage)?;
        let mut table = self.boxes.lock().unwrap_or_else(|e| e.into_inner());
        let Some(held) = table.by_id.get(id) else {
            return Ok(false);
        };
        if let (Some(owner), Some(caller)) = (held.owner, caller)
            && owner != caller
            && caller != pod_core::files::euid()
        {
            return Err(Failure::new(Stage::Proxy, Class::Refused, "the box belongs to another user".to_string()));
        }
        let held = table.by_id.remove(id).expect("the entry is there under the lock");
        remove_files(&held.dir);
        drop(table);
        self.drop_job(&job_of(id));
        let mut line = Line::new("info", "broker.box.remove");
        line.set("box", id);
        self.audit.line(&line);
        Ok(true)
    }

    /// The listener of the box `id` ended: remove its files, unless a new
    /// box of the same id took the place.
    fn box_ended(&self, id: &str, generation: u64) {
        let mut table = self.boxes.lock().unwrap_or_else(|e| e.into_inner());
        if table.by_id.get(id).is_some_and(|h| h.generation == generation) {
            let held = table.by_id.remove(id).expect("the entry is there under the lock");
            remove_files(&held.dir);
        }
    }
}
