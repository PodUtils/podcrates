//! The values that the consumer reads from its environment and its settings
//! file, once, and gives the crate (`docs/design.md`, section 1, rule 6).
//! The crate reads no variable. Each field holds the text of a variable as
//! the consumer read it, so that the crate reads each word as the consumer's
//! own reader did; [`Names`] holds the names that the words of the crate
//! cite.

use pod_identity::KeyName;

use crate::pool::members::Member;

/// What the consumer gives. Its `Debug` shows no token and no lease.
#[derive(Clone)]
pub struct Settings {
    /// A relay token that the user gave: taken before the cache and a mint
    /// (podssh: `PODSSH_RELAY_TOKEN`).
    pub token: Option<String>,
    /// A lease that the user gave, the text of its file
    /// ([`crate::lease::read_file`]; podssh: `--lease-file`): sent in
    /// `X-Relay-Lease` in the place of each token, to the lease's own relay
    /// host alone.
    pub lease: Option<String>,
    /// Connect to no relay (podssh: `PODSSH_OFFLINE`).
    pub offline: bool,
    /// The keys that a signed list of relay hosts may be signed by, as text
    /// (podssh: `PODSSH_RELAY_KEYS`); `none` trusts no key.
    pub keys: Option<String>,
    /// More keys, each with where it is trusted from: the consumer's
    /// settings file and the relay members of its net.
    pub keys_by_settings: Vec<(KeyName, String)>,
    /// The relay members of the net that this host holds, asked for their
    /// lists of hosts.
    pub members: Vec<Member>,
    /// The word of the rank (podssh: `PODSSH_RELAY_RANK`): `no` leaves the
    /// rank out of the order, `auto` ranks in the background.
    pub rank: Option<String>,
    /// The settings file's word of the rank, below the variable: `false`
    /// leaves it out (podssh: `RelayRank no`).
    pub rank_by_file: bool,
    /// The settings file asks for a rank in the background (podssh:
    /// `RelayRank auto`).
    pub rank_auto_by_file: bool,
    /// For tests only, `DELAY_MS,GAP_MS` of the background rank; read by a
    /// build with debug assertions alone (podssh: `PODSSH_RELAY_RANK_PACE`).
    pub rank_pace: Option<String>,
    /// Which sessions take HTTP/2 (podssh: `PODSSH_H2`): `auto`, `yes`, `no`.
    pub h2: Option<String>,
    /// The shape of each HTTP/2 connection of the forward road (podssh:
    /// `--h2-shape`); unset is [`pod_ws::h2_road::Shape::existing`].
    pub h2_shape: Option<pod_ws::h2_road::Shape>,
    /// Which sessions race QUIC (podssh: `PODSSH_QUIC`): `auto`, `yes`, `no`.
    pub quic: Option<String>,
    /// Whether the cleartext road comes last (podssh: `PODSSH_CLEARTEXT`).
    pub cleartext: Option<String>,
    /// The user's byte budget of one session, both ways (podnet:
    /// `PODNET_RELAY_SESSION_BUDGET`, `--relay-budget`): it lowers the budget
    /// of each session of the run, and never raises it
    /// (`relay::byte_budget`). Parse the text with
    /// [`Settings::session_budget_from`].
    pub session_budget: Option<u64>,
    /// Prefer the Split-HTTP transport (`/s/<sid>`) over WebSocket upgrades.
    pub prefer_split: bool,
    /// Put a host of the default list first when its recent opens are much
    /// faster than those of the host that the order puts first
    /// ([`crate::rank_list::adapted_first`]). Off by default (podssh keeps
    /// the order of the operator); podnet turns it on for WARP.
    pub adaptive_order: bool,
    /// The names that the words of the crate cite.
    pub names: Names,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            token: None,
            lease: None,
            offline: false,
            keys: None,
            keys_by_settings: Vec::new(),
            members: Vec::new(),
            rank: None,
            rank_by_file: true,
            rank_auto_by_file: false,
            rank_pace: None,
            h2: None,
            h2_shape: None,
            quic: None,
            cleartext: None,
            session_budget: None,
            prefer_split: false,
            adaptive_order: false,
            names: Names::default(),
        }
    }
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let given = |v: &Option<String>| v.as_ref().map(|_| "<not shown>");
        f.debug_struct("Settings")
            .field("token", &given(&self.token))
            .field("lease", &given(&self.lease))
            .field("offline", &self.offline)
            .field("keys", &self.keys)
            .field("keys_by_settings", &self.keys_by_settings)
            .field("members", &self.members)
            .field("rank", &self.rank)
            .field("rank_by_file", &self.rank_by_file)
            .field("rank_auto_by_file", &self.rank_auto_by_file)
            .field("rank_pace", &self.rank_pace)
            .field("h2", &self.h2)
            .field("h2_shape", &self.h2_shape)
            .field("quic", &self.quic)
            .field("cleartext", &self.cleartext)
            .field("session_budget", &self.session_budget)
            .field("names", &self.names)
            .finish()
    }
}

impl Settings {
    /// Whether the user gave a token or a lease: either one is for one
    /// deployment, so the run asks no pool for more hosts.
    pub fn token_given(&self) -> bool {
        let given = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
        given(&self.token) || given(&self.lease)
    }

    /// The session budget of `text`: a size in bytes, with an optional unit
    /// (`k`, `m`, `g` or `t`, powers of 1024, as `64MiB` or `1g`), at least
    /// [`MIN_SESSION_BUDGET`]. Any other text gives `None`, and the budget
    /// of the relay stays.
    pub fn session_budget_from(text: &str) -> Option<u64> {
        Settings::session_budget_check("the session budget", text).ok()
    }

    /// [`Settings::session_budget_from`] with the one line of a refusal,
    /// which names `flag` (the flag or the variable of the consumer), for
    /// example `--relay-budget takes a size in bytes, with k, m, g or t
    /// from 1048576 to 18446744073709551615, not "abc"`. The caller adds
    /// its own lead.
    pub fn session_budget_check(flag: &'static str, text: &str) -> Result<u64, String> {
        let rule = pod_core::number::Rule::new(
            flag,
            pod_core::number::SIZE,
            pod_core::number::Kind::Bytes,
            MIN_SESSION_BUDGET,
            u64::MAX,
        )
        .needs("a session");
        pod_core::number::check(&rule, text.trim())
    }
}

/// The smallest session budget that a user can set: 1 MiB. A smaller one
/// leaves no room for the bytes in flight.
pub const MIN_SESSION_BUDGET: u64 = 1 << 20;

/// The names of the consumer that the crate's words cite: its name, and the
/// variable or the flag of each setting. The default names are neutral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// The program: `podssh`, `podnet`.
    pub app: String,
    pub token: String,
    pub lease: String,
    pub offline: String,
    pub keys: String,
    pub rank: String,
    pub h2: String,
    pub quic: String,
    pub cleartext: String,
    pub failover: String,
    pub cache_dir: String,
}

impl Default for Names {
    fn default() -> Names {
        Names {
            app: "this client".into(),
            token: "the relay token setting".into(),
            lease: "the lease file setting".into(),
            offline: "the offline setting".into(),
            keys: "the setting of the relay keys".into(),
            rank: "the rank setting".into(),
            h2: "the HTTP/2 setting".into(),
            quic: "the QUIC setting".into(),
            cleartext: "the cleartext setting".into(),
            failover: "the failover setting".into(),
            cache_dir: "the cache directory setting".into(),
        }
    }
}

impl Names {
    /// podssh's names: its variables.
    pub fn podssh() -> Names {
        Names {
            app: "podssh".into(),
            token: "PODSSH_RELAY_TOKEN".into(),
            lease: "--lease-file".into(),
            offline: "PODSSH_OFFLINE".into(),
            keys: "PODSSH_RELAY_KEYS".into(),
            rank: "PODSSH_RELAY_RANK".into(),
            h2: "PODSSH_H2".into(),
            quic: "PODSSH_QUIC".into(),
            cleartext: "PODSSH_CLEARTEXT".into(),
            failover: "PODSSH_RELAY_FAILOVER".into(),
            cache_dir: "PODSSH_CACHE_DIR".into(),
        }
    }
}
