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

/// The variable that holds the token.
const TOKEN_VARIABLE: &str = "PODPORTAL_TOKEN";
/// The variable that holds the SHA-256 of the token.
const DIGEST_VARIABLE: &str = "PODPORTAL_TOKEN_SHA256";

/// The most bytes of a file of the token or of its digest.
const TOKEN_MOST: u64 = 4096;

const DAY: u64 = 24 * 60 * 60;
const PING: Rule = Rule::new("--ping", SPAN, Kind::Span, 1, DAY);
const DEAD_AFTER: Rule = Rule::new("--dead-after", SPAN, Kind::Span, 2, DAY);
const DRAIN: Rule = Rule::new("--drain", SPAN, Kind::Span, 0, DAY);
const MAX_MESSAGE: Rule = Rule::new("--max-message", SIZE, Kind::Bytes, 1, MESSAGE_MOST as u64);

fn ping(raw: &str) -> Result<Duration, String> {
    number::check(&PING, raw).map(Duration::from_secs)
}

fn dead_after(raw: &str) -> Result<Duration, String> {
    number::check(&DEAD_AFTER, raw).map(Duration::from_secs)
}

fn drain(raw: &str) -> Result<Duration, String> {
    number::check(&DRAIN, raw).map(Duration::from_secs)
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

/// The flags of the server.
#[derive(clap::Args, Debug, Clone)]
pub struct Flags {
    /// The address of the listener. It speaks plain HTTP/1.1.
    #[arg(long, value_name = "ADDR:PORT", default_value = "0.0.0.0:8080")]
    pub listen: SocketAddr,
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
    /// The most open connections.
    #[arg(long, value_name = "N", default_value_t = 32, value_parser = clap::value_parser!(u32).range(1..=4096))]
    pub max_connections: u32,
    /// The time between two pings of the server.
    #[arg(long, value_name = "TIME", default_value = "20s", value_parser = ping)]
    pub ping: Duration,
    /// End a client that sends nothing for this time, no pong either.
    #[arg(long, value_name = "TIME", default_value = "60s", value_parser = dead_after)]
    pub dead_after: Duration,
    /// The most bytes of one message of a client, 4 MiB at most.
    #[arg(long, value_name = "SIZE", default_value = "1MiB", value_parser = max_message)]
    pub max_message: usize,
    /// A Unix socket of mode 0600 that answers podportal status.
    #[arg(long, value_name = "PATH")]
    pub status_socket: Option<PathBuf>,
    /// The form of the log: json for one JSON object on each line, or text.
    #[arg(long, value_name = "FORM", default_value = "json", value_parser = shape)]
    pub log: Shape,
    /// Append the log to this file. The default is the error output.
    #[arg(long, value_name = "FILE")]
    pub log_file: Option<PathBuf>,
    /// The time that open connections get after a signal to stop.
    #[arg(long, value_name = "TIME", default_value = "0s", value_parser = drain)]
    pub drain: Duration,
}

/// The values of the two variables, taken out of the environment.
pub struct Given {
    token: Option<Zeroizing<String>>,
    digest: Option<Zeroizing<String>>,
}

impl Given {
    /// Read the variables and remove them. The process must have one thread.
    pub fn take() -> Given {
        Given { token: taken(TOKEN_VARIABLE), digest: taken(DIGEST_VARIABLE) }
    }
}

/// The value of the variable `name`, which leaves the environment. An empty
/// value is none.
fn taken(name: &str) -> Option<Zeroizing<String>> {
    let value = std::env::var_os(name)?;
    let value = value.into_string().unwrap_or_else(|value| value.to_string_lossy().into_owned());
    let value = Zeroizing::new(value);
    wipe(name);
    // SAFETY: `main` calls this before it starts a thread.
    unsafe { std::env::remove_var(name) };
    Some(value).filter(|value| !value.is_empty())
}

/// Write zeros over the value of the variable `name`: the block of the
/// environment that the kernel shows in /proc/PID/environ keeps the bytes of
/// a variable that was only removed.
#[cfg(unix)]
fn wipe(name: &str) {
    let Ok(name) = std::ffi::CString::new(name) else { return };
    // SAFETY: the process has one thread. The value ends with a NUL, it is in
    // memory that the process can write, and nothing holds a pointer to it.
    unsafe {
        let value = libc::getenv(name.as_ptr());
        if !value.is_null() {
            std::ptr::write_bytes(value, 0, libc::strlen(value));
        }
    }
}

#[cfg(not(unix))]
fn wipe(_name: &str) {}

fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

fn usage(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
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
            return Err(usage(format!(
                "give the token in exactly one place: --token-file, --token-sha256-file, {TOKEN_VARIABLE} or \
                 {DIGEST_VARIABLE}"
            )));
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
        let mut targets = Vec::new();
        for text in &self.targets {
            targets.push(Target::parse(text, self.allow_remote_target).map_err(usage)?);
        }
        let settings = Settings {
            path: self.path.clone(),
            target_header: self.target_header.clone(),
            origins: self.origins.clone(),
            max_connections: self.max_connections as usize,
            ping: self.ping,
            dead_after: self.dead_after,
            max_message: self.max_message,
            drain: self.drain,
            ..Settings::new(self.token(given)?, targets)
        };
        settings.check()?;
        Ok(settings)
    }
}
