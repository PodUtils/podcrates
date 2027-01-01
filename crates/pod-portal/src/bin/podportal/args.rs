//! The flags of `podportal serve`, and the token from its one source: a
//! private file, a file of its digest, or a variable.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use pod_core::number::{self, Kind, Rule, SIZE, SPAN};
use pod_core::{Class, Failure, Stage};
use pod_portal::{Form, MESSAGE_MOST, Settings, Target, Token};
use zeroize::Zeroizing;

use super::log::Shape;
use super::road::PAIR_VARIABLE;

/// The variable that holds the token.
const TOKEN_VARIABLE: &str = "PODPORTAL_TOKEN";
/// The variable that holds the SHA-256 of the token.
pub const DIGEST_VARIABLE: &str = "PODPORTAL_TOKEN_SHA256";

/// The most bytes of a file of the token or of its digest.
const TOKEN_MOST: u64 = 4096;

const DAY: u64 = 24 * 60 * 60;
const PING: Rule = Rule::new("--ping", SPAN, Kind::Span, 1, DAY);
const DEAD_AFTER: Rule = Rule::new("--dead-after", SPAN, Kind::Span, 2, DAY);
const STALL_AFTER: Rule = Rule::new("--stall-after", SPAN, Kind::Span, 1, 2 * DAY);
const DRAIN: Rule = Rule::new("--drain", SPAN, Kind::Span, 0, 7 * DAY);
const WAIT_PORT: Rule = Rule::new("--wait-port", SPAN, Kind::Span, 0, 60 * 60);
const KILL_HUNG: Rule = Rule::new("--kill-hung", SPAN, Kind::Span, 1, 10 * 60);
const AHEAD_LIFE: Rule = Rule::new("--ahead-life", SPAN, Kind::Span, 1, DAY);
const RESUME: Rule = Rule::new("--resume", SPAN, Kind::Span, 0, DAY);
const QUEUE: Rule = Rule::new("--queue", SPAN, Kind::Span, 0, 60);
const MAX_MESSAGE: Rule = Rule::new("--max-message", SIZE, Kind::Bytes, 1, MESSAGE_MOST as u64);

fn ping(raw: &str) -> Result<Duration, String> {
    number::check(&PING, raw).map(Duration::from_secs)
}

fn dead_after(raw: &str) -> Result<Duration, String> {
    number::check(&DEAD_AFTER, raw).map(Duration::from_secs)
}

fn stall_after(raw: &str) -> Result<Duration, String> {
    number::check(&STALL_AFTER, raw).map(Duration::from_secs)
}

fn drain(raw: &str) -> Result<Duration, String> {
    number::check(&DRAIN, raw).map(Duration::from_secs)
}

fn wait_port(raw: &str) -> Result<Duration, String> {
    number::check(&WAIT_PORT, raw).map(Duration::from_secs)
}

fn kill_hung(raw: &str) -> Result<Duration, String> {
    number::check(&KILL_HUNG, raw).map(Duration::from_secs)
}

fn ahead_life(raw: &str) -> Result<Duration, String> {
    number::check(&AHEAD_LIFE, raw).map(Duration::from_secs)
}

fn resume(raw: &str) -> Result<Duration, String> {
    number::check(&RESUME, raw).map(Duration::from_secs)
}

fn queue(raw: &str) -> Result<Duration, String> {
    number::check(&QUEUE, raw).map(Duration::from_secs)
}

fn max_message(raw: &str) -> Result<usize, String> {
    // The rule bounds the value far under 32 bits.
    number::check(&MAX_MESSAGE, raw).map(|bytes| bytes as usize)
}

fn form(raw: &str) -> Result<Form, String> {
    match raw {
        "text" => Ok(Form::Text),
        "hex" => Ok(Form::Hex),
        _ => Err("give text or hex".to_string()),
    }
}

fn shape(raw: &str) -> Result<Shape, String> {
    match raw {
        "json" => Ok(Shape::Json),
        "text" => Ok(Shape::Text),
        _ => Err("give json or text".to_string()),
    }
}

/// The most bytes of the file name of the status socket: a file name has 255, and
/// a new socket is made beside the path with its process id in its name.
const SOCKET_NAME: usize = 240;

// The flags of the server.
#[derive(clap::Args, Debug, Clone)]
pub struct Flags {
    /// The address of the listener. It speaks plain HTTP/1.1.
    #[arg(long, value_name = "ADDR:PORT", default_value = "0.0.0.0:8080")]
    pub listen: SocketAddr,
    /// Wait for the port for at most this time when another program has it.
    #[arg(long, value_name = "TIME", default_value = "0s", value_parser = wait_port)]
    pub wait_port: Duration,
    /// Take the listener of the server that answers at --status-socket. No
    /// connection is refused or lost. The old server then ends as after a
    /// signal, with its own --drain. With no such server, this flag does
    /// nothing.
    #[arg(long, requires = "status_socket")]
    pub replace: bool,
    /// With --replace, end the old server when it gives no answer for this
    /// time, and take its port. Its connections end. podportal ends no process
    /// that is not proven to be the old server: the exit code is 81 then.
    #[arg(long, value_name = "TIME", requires = "replace", value_parser = kill_hung)]
    pub kill_hung: Option<Duration>,
    /// Start a parent that starts the server again when it dies. The parent holds
    /// the port, so no connection is refused until the next server accepts. A
    /// signal to stop ends both.
    #[arg(long)]
    pub supervise: bool,
    /// The supervisor sets this flag when it starts a server.
    #[arg(long, conflicts_with = "supervise")]
    pub supervised: bool,
    /// The path of the upgrade. PATH/NAME selects the target NAME.
    #[arg(long, value_name = "PATH", default_value = "/ws")]
    pub path: String,
    /// A target: NAME=ADDR:PORT, or NAME=@FILE with an owner file. Give the
    /// flag again for each target. The first target is the default.
    #[arg(long = "target", value_name = "NAME=TO", required = true)]
    pub targets: Vec<String>,
    /// Permit a target that is not on the loopback.
    #[arg(long)]
    pub allow_remote_target: bool,
    /// A request header that names the target.
    #[arg(long, value_name = "NAME")]
    pub target_header: Option<String>,
    /// The request header that carries the token. Authorization has the form
    /// Bearer TOKEN.
    #[arg(long, value_name = "NAME", default_value = "Authorization")]
    pub token_header: String,
    /// The file of the token. The file must be private.
    #[arg(long, value_name = "FILE")]
    pub token_file: Option<PathBuf>,
    /// The file of the SHA-256 of the token, in 64 hex digits.
    #[arg(long, value_name = "FILE")]
    pub token_sha256_file: Option<PathBuf>,
    /// What the SHA-256 covers: text for the text of the header, or hex for
    /// the 32 bytes that its hex digits give.
    #[arg(long, value_name = "FORM", default_value = "text", value_parser = form)]
    pub token_form: Form,
    /// An exact Origin that a request can have. Give the flag again for each
    /// one. A request with no Origin is then refused too.
    #[arg(long = "origin", value_name = "URL")]
    pub origins: Vec<String>,
    /// The most open connections. With --resume, a session whose client is away
    /// takes no place. As many such sessions wait at most, and with one more the
    /// session that waited the longest ends.
    #[arg(long, value_name = "N", default_value_t = 32, value_parser = clap::value_parser!(u32).range(1..=4096))]
    pub max_connections: u32,
    /// Let a login wait for this time when each connection of the limit is in
    /// use, one minute at most. 256 logins can wait, and the oldest one is
    /// first. With 0, it gets busy at once.
    #[arg(long, value_name = "TIME", default_value = "0s", value_parser = queue)]
    pub queue: Duration,
    /// The most connections that clients open ahead, with ?dial=lazy in the
    /// request. They wait for their first data with no connection to the
    /// target, and take no place of --max-connections. With 0, podportal dials
    /// each target at the upgrade.
    #[arg(long, value_name = "N", default_value_t = 32, value_parser = clap::value_parser!(u32).range(0..=4096))]
    pub max_ahead: u32,
    /// The longest time that a connection waits ahead.
    #[arg(long, value_name = "TIME", default_value = "30m", value_parser = ahead_life)]
    pub ahead_life: Duration,
    /// Keep a session for this time after its WebSocket broke, with its target, for
    /// a client that asks for it. The client comes back and goes on with no byte
    /// lost. With 0, a session ends with its WebSocket.
    #[arg(long, value_name = "TIME", default_value = "0s", value_parser = resume)]
    pub resume: Duration,
    /// The time between two pings of the server.
    #[arg(long, value_name = "TIME", default_value = "20s", value_parser = ping)]
    pub ping: Duration,
    /// End a client that sends nothing for this time, no pong either, also while
    /// bytes wait for it or for its target.
    #[arg(long, value_name = "TIME", default_value = "60s", value_parser = dead_after)]
    pub dead_after: Duration,
    /// End a connection when bytes wait for its target, and the target
    /// acknowledges none for this time. The default is two times --dead-after.
    /// A guest can stand still for minutes while its disk is busy, and then go
    /// on. Give a longer time for such a guest.
    #[arg(long, value_name = "TIME", value_parser = stall_after)]
    pub stall_after: Option<Duration>,
    /// The most bytes of one message of a client, 4 MiB at most. A client
    /// that sends a larger one gets the close code 1009.
    #[arg(long, value_name = "SIZE", default_value = "1MiB", value_parser = max_message)]
    pub max_message: usize,
    /// A Unix socket of mode 0600 that answers podportal status. A new server
    /// takes the place of the old one there. A server that cannot make the
    /// socket goes on with no status. The path can have any length.
    #[arg(long, value_name = "PATH")]
    pub status_socket: Option<PathBuf>,
    /// The form of the log: json for one JSON object on each line, or text.
    #[arg(long, value_name = "FORM", default_value = "json", value_parser = shape)]
    pub log: Shape,
    /// Append the log to this file. The default is the error output.
    #[arg(long, value_name = "FILE")]
    pub log_file: Option<PathBuf>,
    /// The time that open connections get after a signal to stop, 7 days at
    /// most.
    #[arg(long, value_name = "TIME", default_value = "0s", value_parser = drain)]
    pub drain: Duration,
}

/// The values of the variables with a credential, taken out of the environment.
pub struct Given {
    token: Option<Zeroizing<String>>,
    digest: Option<Zeroizing<String>>,
    /// The pair of a node or of an operator.
    pub pair: Option<Zeroizing<String>>,
}

impl Given {
    /// Read the variables and remove them. The process must have one thread.
    pub fn take() -> Given {
        Given { token: taken(TOKEN_VARIABLE), digest: taken(DIGEST_VARIABLE), pair: taken(PAIR_VARIABLE) }
    }

    /// The SHA-256 of the token of a variable, as `flags` want it, in hex digits:
    /// a supervisor keeps no token. None when no variable has one.
    #[cfg(target_os = "linux")]
    pub fn digest(self, flags: &Flags) -> Result<Option<String>, Failure> {
        match (self.token, self.digest) {
            (Some(_), Some(_)) => Err(one_place()),
            (Some(token), None) => {
                let token = Token::new(&flags.token_header, flags.token_form, token.trim()).map_err(config)?;
                Ok(Some(token.digest_hex()))
            }
            (None, digest) => Ok(digest.map(|digest| digest.trim().to_string())),
        }
    }

    /// The token `token` alone, with no variable.
    #[cfg(test)]
    pub fn of(token: &str) -> Given {
        Given { token: Some(Zeroizing::new(token.to_string())), digest: None, pair: None }
    }
}

/// The value of the variable `name`, which leaves the environment, also when
/// it is there more than one time: the first value counts. An empty value is
/// none.
fn taken(name: &str) -> Option<Zeroizing<String>> {
    let value = std::env::var_os(name)?;
    let value = value.into_string().unwrap_or_else(|value| value.to_string_lossy().into_owned());
    let value = Zeroizing::new(value);
    remove(name);
    Some(value).filter(|value| !value.is_empty())
}

/// Write zeros over each entry `NAME=VALUE` of the variable `name`: the
/// block of the environment that the kernel shows in /proc/PID/environ keeps
/// the bytes of a variable that was only removed. An entry with no name is no
/// variable, so the next search finds the next entry of the name.
#[cfg(unix)]
fn remove(name: &str) {
    let Ok(wanted) = std::ffi::CString::new(name) else { return };
    // SAFETY: `main` calls this before it starts a thread. The value is a
    // part of its entry, after the name and `=`. The entry ends with a NUL,
    // it is in memory that the process can write, and nothing holds a pointer
    // to it. Each pass removes one entry, so the loop ends.
    unsafe {
        loop {
            let value = libc::getenv(wanted.as_ptr());
            if value.is_null() {
                return;
            }
            let before = name.len() + 1;
            std::ptr::write_bytes(value.sub(before), 0, before + libc::strlen(value));
        }
    }
}

#[cfg(not(unix))]
fn remove(name: &str) {
    // SAFETY: `main` calls this before it starts a thread.
    unsafe { std::env::remove_var(name) };
}

fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

fn usage(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
}

/// A token with no source, or with more than one.
fn one_place() -> Failure {
    usage(format!(
        "give the token in exactly one place: --token-file, --token-sha256-file, {TOKEN_VARIABLE} or {DIGEST_VARIABLE}"
    ))
}

impl Flags {
    /// The check of the token, from its one source.
    fn token(&self, given: Given) -> Result<Token, Failure> {
        let sources = [
            self.token_file.is_some(),
            self.token_sha256_file.is_some(),
            given.token.is_some(),
            given.digest.is_some(),
        ];
        if sources.iter().filter(|there| **there).count() != 1 {
            return Err(one_place());
        }
        let (header, form) = (self.token_header.as_str(), self.token_form);
        let token = if let Some(file) = &self.token_file {
            let bytes = Zeroizing::new(pod_core::files::read_secret(file, TOKEN_MOST).map_err(config)?);
            let text = std::str::from_utf8(&bytes).map_err(|_| config("the file of the token is not text"))?;
            Token::new(header, form, text.trim())
        } else if let Some(file) = &self.token_sha256_file {
            let text = pod_core::files::read_public_text(file, TOKEN_MOST)
                .map_err(|e| config(format!("{}: {}", file.display(), pod_core::text::file_words(file, &e))))?;
            Token::of_digest(header, form, text.trim())
        } else if let Some(token) = &given.token {
            Token::new(header, form, token.trim())
        } else {
            Token::of_digest(header, form, given.digest.as_ref().map_or("", |digest| digest.trim()))
        };
        token.map_err(config)
    }

    /// The settings of the server.
    pub fn settings(&self, given: Given) -> Result<Settings, Failure> {
        let name = self.status_socket.as_ref().and_then(|path| path.file_name()).map_or(0, |name| name.len());
        if name > SOCKET_NAME {
            return Err(usage(format!(
                "the file name of --status-socket has {name} bytes: give one of {SOCKET_NAME} bytes at most"
            )));
        }
        let mut targets = Vec::new();
        for text in &self.targets {
            targets.push(Target::parse(text, self.allow_remote_target).map_err(usage)?);
        }
        let settings = Settings {
            path: self.path.clone(),
            target_header: self.target_header.clone(),
            origins: self.origins.clone(),
            max_connections: self.max_connections as usize,
            queue: self.queue,
            max_ahead: self.max_ahead as usize,
            ahead_life: self.ahead_life,
            resume: self.resume,
            ping: self.ping,
            dead_after: self.dead_after,
            stall_after: self.stall_after.unwrap_or(self.dead_after * 2),
            max_message: self.max_message,
            drain: self.drain,
            ..Settings::new(self.token(given)?, targets)
        };
        settings.check()?;
        Ok(settings)
    }
}
