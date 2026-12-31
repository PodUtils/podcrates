//! `podportal node`: the node of a pair. It stands at the relay of the pair and
//! gives each session of an operator to a local target, whose owner it checks
//! again for each one. A session outlives a lost link.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use pod_core::number::{self, Kind, Rule, SPAN};
use pod_core::{Class, Failure, Stage};
use pod_portal::node::Local;
use pod_portal::{Target, To};
use pod_relay::failure::quiet;
use pod_relay::pair::given::parse_node_part;
use pod_relay::reverse::{self, By, Exit, Layered, NodeConfig, NodeState, Step, Steps, Wire};
use pod_session::replay::DEFAULT_CAPACITY;
use serde_json::json;
use zeroize::Zeroizing;

use super::road::{self, WayFlags};
use super::run::Signals;

const KEEP: Rule = Rule::new("--keep", SPAN, Kind::Span, 1, 72 * 60 * 60);

fn keep(raw: &str) -> Result<Duration, String> {
    number::check(&KEEP, raw).map(Duration::from_secs)
}

/// The bound on the owner check and the dial of the target.
const DIAL: Duration = Duration::from_secs(5);

/// The flags of the node.
#[derive(clap::Args, Debug, Clone)]
pub struct NodeFlags {
    /// The node's part of the pair, a private file, or - for the standard input.
    /// PODPORTAL_PAIR can hold it too.
    #[arg(long, value_name = "FILE")]
    pub pair_file: Option<PathBuf>,
    /// The local target of each session. With --to-owner, the owner file must
    /// have this port.
    #[arg(long, value_name = "ADDR:PORT", required_unless_present = "to_owner")]
    pub to: Option<String>,
    /// The owner file of the target. podportal reads it again and checks the
    /// process for each session, as serve does for a target NAME=@FILE.
    #[arg(long, value_name = "FILE")]
    pub to_owner: Option<PathBuf>,
    /// Permit a target that is not on the loopback.
    #[arg(long, conflicts_with = "to_owner")]
    pub allow_remote_target: bool,
    /// The most sessions at one time, also the ones that wait for a lost
    /// operator. Each one takes 4 MiB of memory at most.
    #[arg(long, value_name = "N", default_value_t = 16, value_parser = clap::value_parser!(u16).range(1..=64))]
    pub sessions: u16,
    /// Keep a session whose operator is lost for this time.
    #[arg(long, value_name = "TIME", default_value = "10m", value_parser = keep)]
    pub keep: Duration,
    /// Write one JSON object on the standard output for each step: ready, up,
    /// down, renewed and not_renewed.
    #[arg(long)]
    pub json: bool,
    /// Keep the state of the node in this file, as one JSON object: the pair, its
    /// end now and whether operators reach the node.
    #[arg(long, value_name = "FILE")]
    pub status_file: Option<PathBuf>,
    #[command(flatten)]
    pub way: WayFlags,
}

impl NodeFlags {
    fn local(&self) -> Result<Local, Failure> {
        let usage = |why: String| Failure::new(Stage::Host, Class::Usage, why);
        // The name of a target is of the server alone.
        let to = self.to.as_deref().map(|to| Target::parse(&format!("to={to}"), self.allow_remote_target));
        let to = to.transpose().map_err(|why| usage(why.replacen("the target to", "--to", 1)))?.map(|target| target.to);
        Ok(match (&self.to_owner, to) {
            (Some(file), Some(To::Address(at))) => {
                Local { to: To::OwnerFile(file.clone()), port: Some(at.port()), limit: DIAL }
            }
            (Some(file), None) => Local { to: To::OwnerFile(file.clone()), port: None, limit: DIAL },
            (None, Some(to @ To::Address(_))) => Local { to, port: None, limit: DIAL },
            _ => return Err(usage("--to is ADDR:PORT; give an owner file with --to-owner".to_string())),
        })
    }
}

/// What the node says of itself: a line for each step, and the state file.
struct Told {
    name: String,
    json: bool,
    file: Option<PathBuf>,
    node: Arc<NodeState>,
    /// Whether the relay took a socket before, and whether one stands now.
    before: AtomicBool,
    online: AtomicBool,
}

impl Told {
    fn step(&self, step: Step) {
        let ends = self.node.pair_ends_ms();
        let (event, why) = match &step {
            Step::Up => (if self.before.swap(true, SeqCst) { "up" } else { "ready" }, None),
            Step::Down { by, .. } => ("down", Some(down(by))),
            Step::Renewed(_) => ("renewed", None),
            // Its words name the relay.
            Step::NotRenewed(_) => ("not_renewed", None),
        };
        if matches!(step, Step::Up | Step::Down { .. }) {
            self.online.store(matches!(step, Step::Up), SeqCst);
        }
        // First: who reads the line then finds the state.
        self.keep();
        if self.json {
            let mut line = json!({ "schema": 1, "event": event, "pair": self.name, "expires": ends });
            if event == "ready" {
                line["pid"] = json!(std::process::id());
                line["version"] = json!(env!("CARGO_PKG_VERSION"));
            }
            if let Some(why) = why {
                line["why"] = json!(why);
            }
            // A reader that went away ends no node.
            let _ = super::say(&format!("{line}\n"));
        } else {
            let why = why.map(|why| format!(": {why}")).unwrap_or_default();
            eprintln!("podportal: node: {event}{why}");
        }
    }

    /// Write the state.
    fn keep(&self) {
        let Some(file) = &self.file else { return };
        let (online, ends) = (self.online.load(SeqCst), self.node.pair_ends_ms());
        let state = json!({
            "schema": 1, "pid": std::process::id(), "pair": self.name, "online": online, "expires": ends,
        });
        let written = pod_core::files::replace(file, state.to_string().as_bytes(), pod_core::files::Mode::Exact(0o600));
        if let Err(e) = written {
            eprintln!("podportal: node: the state is not written: {}", pod_core::text::io_words(&e));
        }
    }
}

/// Why no operator reaches the node, with no host.
fn down(by: &By) -> String {
    match by {
        By::Link => "the link to the relay ended".to_string(),
        By::Pair(_) => "the pair is over".to_string(),
        By::Replaced => "another node of the pair took its place".to_string(),
        By::Held => "the relay still has a node of the pair".to_string(),
        By::Connect(e) => {
            let (stage, class) = e.stage_and_class();
            quiet(stage, class)
        }
    }
}

/// Run the node until a signal, or until its pair is over.
pub fn run(flags: &NodeFlags, given: Option<Zeroizing<String>>) -> Result<i32, Failure> {
    let local = flags.local()?;
    let text = road::pair(flags.pair_file.as_deref(), given, true)?;
    let pair = parse_node_part(&text).map_err(|why| road::config(format!("the pair cannot be used: {why}")))?;
    drop(text);
    let (ctx, trust) = flags.way.open(&|name| std::env::var_os(name))?;
    let node = Arc::new(NodeState::default());
    let told = Arc::new(Told {
        name: pair.name.clone(),
        json: flags.json,
        file: flags.status_file.clone(),
        node: node.clone(),
        before: AtomicBool::new(false),
        online: AtomicBool::new(false),
    });
    let sink = told.clone();
    let steps = Steps::new(move |step| sink.step(step));
    let settings =
        pod_session::Settings { half_close: true, resume_deadline: flags.keep, ..pod_session::Settings::default() };
    let budget = usize::from(flags.sessions) * DEFAULT_CAPACITY;
    let handler = Arc::new(Layered::new(local, settings.on_the_pair(), budget));
    let runtime = pod_alloc::runtime(tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all())
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the threads of the node", e))?;
    let exit = runtime.block_on(async {
        let mut signals = Signals::new()?;
        let mut config = NodeConfig {
            pair,
            label: None,
            trust: &trust,
            ctx: &ctx,
            timeout: road::CONNECT,
            settings: reverse::Settings { node, steps, ..reverse::Settings::default() },
            repair: None,
            wire: Wire::Tls,
            say: None,
        };
        // On the heap: the future of the node is larger than a small stack.
        Ok::<_, Failure>(
            Box::pin(reverse::run(&mut config, handler, Box::pin(async move { signals.next().await }))).await,
        )
    })?;
    runtime.shutdown_timeout(Duration::from_millis(100));
    told.online.store(false, SeqCst);
    told.keep();
    ended(exit)
}

/// The exit code of the end of a node; no word of it names the relay.
fn ended(exit: Exit) -> Result<i32, Failure> {
    let (class, why) = match exit {
        Exit::Stopped => return Ok(super::manual::EXIT_OK),
        Exit::NameInUse => (Class::TempFail, "the relay has another node of the pair"),
        Exit::PairStopped => (Class::Refused, "the owner ended the pair"),
        Exit::PairExpired => (Class::Refused, "the pair reached its end"),
        Exit::Forbidden(_) => (Class::Refused, "the relay refused the pair: it ended, or its token is wrong"),
        Exit::Unusable(_) => (Class::Config, "the node cannot connect as it is set: its proxy, its trust or its relay"),
        Exit::NoReverseRoad(_) => (Class::Unavailable, "the relay serves no node"),
    };
    Err(Failure::new(Stage::Relay, class, why))
}
