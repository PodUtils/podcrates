//! The log: one line for each note, as JSON in the form of
//! `schemas/log.v1.schema.json` or as text, to the error output or to a
//! file. A thread of its own writes the lines: a pipe that nobody reads
//! does not stop a connection. At SIGHUP the thread opens the file again, so
//! that logrotate can rename it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::{Duration, SystemTime};

use pod_core::{Class, Failure, Stage};
use pod_portal::Note;
use serde::Serialize;
use serde_json::{Map, Value};

/// The lines that wait for the writer. A line over it is dropped.
const WAITING: usize = 1024;

/// The time for the last lines at the end.
const FLUSH: Duration = Duration::from_secs(1);

/// The form of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Json,
    Text,
}

enum Item {
    Line(String),
    /// Tell when each line before this one is written.
    Flush(SyncSender<()>),
    /// Look at [`Log::again`] with no line to write.
    #[cfg_attr(not(unix), allow(dead_code))]
    Wake,
}

/// The log of one process.
pub struct Log {
    shape: Shape,
    to: SyncSender<Item>,
    /// Open the file again before the next line. It is no [`Item`], as a full
    /// queue drops one.
    #[cfg_attr(not(unix), allow(dead_code))]
    again: Arc<AtomicBool>,
    /// Whether the log goes to a file.
    #[cfg_attr(not(unix), allow(dead_code))]
    file: bool,
}

/// One JSON line: its keys in the order of the schema.
#[derive(Serialize)]
struct Line<'a> {
    schema: u32,
    time: String,
    level: &'a str,
    event: &'a str,
    fields: &'a Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class: Option<&'static str>,
}

/// `note` as one line with its end, at the time `at`.
pub fn line(shape: Shape, note: &Note, at: SystemTime) -> String {
    let ms = at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.subsec_millis());
    let time = pod_core::clock::rfc3339(at).replace('Z', &format!(".{ms:03}Z"));
    if shape == Shape::Text {
        return format!("{time} {} {note}\n", note.level);
    }
    let line = Line {
        schema: pod_core::LOG_SCHEMA,
        time,
        level: note.level,
        event: note.event,
        fields: &note.fields,
        stage: note.failure.map(|(stage, _)| stage.name()),
        class: note.failure.map(|(_, class)| class.name()),
    };
    serde_json::to_string(&line).unwrap_or_default() + "\n"
}

impl Log {
    /// The log to `file`, or to the error output.
    pub fn open(shape: Shape, file: Option<&Path>) -> Result<Log, Failure> {
        let out: Box<dyn Write + Send> = match file {
            Some(path) => Box::new(append(path)?),
            None => Box::new(std::io::stderr()),
        };
        let (to, items) = sync_channel(WAITING);
        let again = Arc::new(AtomicBool::new(false));
        let mut writer = Writer { out, shape, file: file.map(Path::to_path_buf), again: again.clone() };
        std::thread::Builder::new()
            .name("log".into())
            .spawn(move || writer.run(&items))
            .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the thread of the log", e))?;
        Ok(Log { shape, to, again, file: file.is_some() })
    }

    /// Open the file again at each SIGHUP, from now on, inside a runtime of
    /// tokio. With no file, SIGHUP keeps its default action.
    #[cfg(unix)]
    pub fn open_again_at_hangup(&self) -> Result<(), Failure> {
        use tokio::signal::unix::{SignalKind, signal};
        if !self.file {
            return Ok(());
        }
        let mut hangup = signal(SignalKind::hangup())
            .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "taking the signal of the log", e))?;
        let (to, again) = (self.to.clone(), self.again.clone());
        tokio::spawn(async move {
            while hangup.recv().await.is_some() {
                again.store(true, Ordering::SeqCst);
                let _ = to.try_send(Item::Wake);
            }
        });
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn open_again_at_hangup(&self) -> Result<(), Failure> {
        Ok(())
    }

    pub fn note(&self, note: &Note) {
        let _ = self.to.try_send(Item::Line(line(self.shape, note, SystemTime::now())));
    }

    /// Wait a short time until each line is written.
    pub fn flush(&self) {
        let (done, wait) = sync_channel(1);
        if self.to.try_send(Item::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH);
        }
    }
}

/// What the thread of the log holds.
struct Writer {
    out: Box<dyn Write + Send>,
    shape: Shape,
    file: Option<PathBuf>,
    again: Arc<AtomicBool>,
}

impl Writer {
    fn run(&mut self, items: &Receiver<Item>) {
        while let Ok(item) = items.recv() {
            if self.again.swap(false, Ordering::SeqCst) {
                self.open_again();
            }
            match item {
                Item::Line(line) => self.write(&line),
                Item::Flush(done) => {
                    let _ = self.out.flush();
                    let _ = done.send(());
                }
                Item::Wake => {}
            }
        }
    }

    // A full disk loses lines, not connections.
    fn write(&mut self, line: &str) {
        let _ = self.out.write_all(line.as_bytes());
    }

    /// The file at the path of the log, in place of the open one. When it
    /// cannot be opened, the lines go on into the open one.
    fn open_again(&mut self) {
        let Some(path) = &self.file else { return };
        match append(path) {
            Ok(file) => self.out = Box::new(file),
            Err(e) => {
                let note = Note::warn("portal.log_kept").failed(&e);
                self.write(&line(self.shape, &note, SystemTime::now()));
            }
        }
    }
}

/// The file at `path`, opened to append, with the mode 0600 when it is new.
fn append(path: &Path) -> Result<std::fs::File, Failure> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map_err(|e| {
        Failure::caused(Stage::Host, Class::CantCreate, format!("opening the log file {}", path.display()), e)
    })
}
