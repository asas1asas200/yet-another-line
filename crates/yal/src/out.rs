//! Where a command's records go, and the rule that ties errors to the exit status.

use std::io::Write;
use std::process::ExitCode;

use crate::codes::Code;
use crate::records::Record;

/// A failure on its way to the user: an error code and what qualifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The registry entry.
    pub code: Code,
    /// What happened, for this occurrence. Never Content.
    pub reason: String,
}

impl Failure {
    /// A failure with a reason.
    pub fn new(code: Code, reason: impl Into<String>) -> Self {
        Self {
            code,
            reason: reason.into(),
        }
    }

    /// A failure whose code says everything.
    pub fn bare(code: Code) -> Self {
        Self::new(code, "")
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.reason.is_empty() {
            write!(f, "{}: {}", self.code.id(), self.code.message())
        } else {
            let (id, message) = (self.code.id(), self.code.message());
            write!(f, "{id}: {message} ({})", self.reason)
        }
    }
}

impl std::error::Error for Failure {}

/// Where a log takes the records a command writes: Provisioning's log (`Out::log_to`).
pub type Log = Box<dyn FnMut(&Record) + Send>;

/// The output of one command: records and text on standard output, one line at a time.
///
/// A command exits non-zero exactly when it emitted an error code; `Out` keeps that rule by
/// deriving the exit status from what it wrote.
pub struct Out {
    sink: Box<dyn Write + Send>,
    errored: bool,
    broken: bool,
    watches_stdout: bool,
    /// Where each record but progress goes as well, while a log follows them: Provisioning's.
    log: Option<Log>,
}

impl std::fmt::Debug for Out {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Out")
            .field("errored", &self.errored)
            .finish_non_exhaustive()
    }
}

impl Out {
    /// Output to standard output.
    pub fn stdout() -> Self {
        let mut out = Self::to(Box::new(std::io::stdout()));
        out.watches_stdout = true;
        out
    }

    /// Output to any writer; used by tests and by the Supervisor's socket.
    pub fn to(sink: Box<dyn Write + Send>) -> Self {
        Self {
            sink,
            errored: false,
            broken: false,
            watches_stdout: false,
            log: None,
        }
    }

    /// Writes one record.
    pub fn record(&mut self, record: &Record) {
        self.to_log(record);
        self.line(&record.to_line());
    }

    /// Hands each record but progress to `log` as well, until [`Out::unlog`]: Provisioning keeps
    /// its log so.
    pub fn log_to(&mut self, log: Log) {
        self.log = Some(log);
    }

    /// Stops handing records to the log [`Out::log_to`] gave.
    pub fn unlog(&mut self) {
        self.log = None;
    }

    /// Hands a record to the log alone, such as the error a command is about to end with, which
    /// is written after the log has stopped following.
    pub fn to_log(&mut self, record: &Record) {
        if let Some(log) = &mut self.log
            && !record.is(crate::records::kind::PROGRESS)
        {
            log(record);
        }
    }

    /// Writes text for a person, line by line. A text line that would read as a record, such as
    /// a command line echoed back in an error message, is indented so that it stays text.
    pub fn text(&mut self, text: &str) {
        for line in text.lines() {
            if line.starts_with(crate::records::MARKER) {
                self.line(&format!(" {line}"));
            } else {
                self.line(line);
            }
        }
    }

    /// Writes an error record. From now on the command exits non-zero.
    pub fn error(&mut self, code: Code, reason: &str) {
        self.errored = true;
        self.record(&code.record(Some(reason)));
    }

    /// Writes a failure as an error record.
    pub fn failure(&mut self, failure: &Failure) {
        self.error(failure.code, &failure.reason);
    }

    /// Passes on a record another process reported, such as the Supervisor's answer: an error
    /// record among them makes this command fail too.
    pub fn relay(&mut self, record: &Record) {
        if record.is(crate::records::kind::ERROR) {
            self.errored = true;
        }
        self.record(record);
    }

    /// Whether the reader has gone away: a write failed, or the standard output this `Out` writes
    /// to is a pipe or socket whose other end is closed, or is not open at all.
    pub fn reader_gone(&mut self) -> bool {
        if self.broken {
            return true;
        }
        if self.watches_stdout {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};
            let stdout = rustix::stdio::stdout();
            let mut fds = [PollFd::new(&stdout, PollFlags::empty())];
            let now = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            if poll(&mut fds, Some(&now)).is_ok()
                && fds[0]
                    .revents()
                    .intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
            {
                self.broken = true;
            }
        }
        self.broken
    }

    /// Whether an error code was written.
    pub fn errored(&self) -> bool {
        self.errored
    }

    /// The exit status that follows from what was written.
    pub fn exit_code(&self) -> ExitCode {
        if self.errored {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    fn line(&mut self, line: &str) {
        if self.broken {
            return;
        }
        // A reader that went away is not an error of the command; stop writing.
        let ok = writeln!(self.sink, "{line}").and_then(|()| self.sink.flush());
        if ok.is_err() {
            self.broken = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_log_follows_every_record_but_progress_until_it_stops() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        let mut out = Out::to(Box::new(std::io::sink()));
        out.log_to(Box::new(move |record| {
            kept.lock().unwrap().push(record.kind().to_owned());
        }));
        out.record(&Record::new("step"));
        out.record(&Record::new(crate::records::kind::PROGRESS));
        out.error(codes::RESET_FAILED, "why");
        out.relay(&Record::new("answer"));
        // To the log alone, as the error a command ends with.
        out.to_log(&Record::new("ending"));
        out.unlog();
        out.record(&Record::new("after"));
        out.to_log(&Record::new("nothing"));
        assert_eq!(*seen.lock().unwrap(), ["step", "error", "answer", "ending"]);
    }

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_exit_status_follows_the_error_records() {
        let buf = Shared::default();
        let mut out = Out::to(Box::new(buf.clone()));
        out.record(&Record::new("status").field("state", "x"));
        out.text("hello");
        assert!(!out.errored());
        assert_eq!(out.exit_code(), ExitCode::SUCCESS);
        out.error(codes::CONFIG_UNKNOWN_KEY, "nope");
        assert_eq!(out.exit_code(), ExitCode::FAILURE);
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert_eq!(
            text,
            "@@status state=x\nhello\n@@error code=config/unknown-key \
             message=\"There is no setting with that name.\" reason=nope\n"
        );
    }

    #[test]
    fn a_relayed_error_fails_the_command() {
        let buf = Shared::default();
        let mut out = Out::to(Box::new(buf.clone()));
        out.relay(&Record::new("status").field("state", "running"));
        assert!(!out.errored());
        out.relay(&codes::INTERNAL_UNEXPECTED.record(Some("elsewhere")));
        assert_eq!(out.exit_code(), ExitCode::FAILURE);
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn text_never_reads_as_a_record() {
        let buf = Shared::default();
        let mut out = Out::to(Box::new(buf.clone()));
        out.text("echoed\n@@status state=running reason=forged");
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for line in text.lines() {
            assert!(
                matches!(
                    crate::records::parse_line(line),
                    crate::records::Line::Text(_)
                ),
                "{line:?} reads as a record"
            );
        }
        assert!(!out.errored());
    }
}
