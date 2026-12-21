//! Progress records for long steps, at a pace a reader can follow: one for every hundredth of the
//! work or a quarter of a second, whichever comes first, and always the last.

use std::time::{Duration, Instant};

use crate::out::Out;
use crate::records::{Record, kind};

const INTERVAL: Duration = Duration::from_millis(250);

/// What progress is reported for: the `step` key of a progress record. The Launcher window shows
/// each by name, so every one has a translation there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Bytes of a file received.
    Download,
    /// Bytes checked against a checksum.
    Verify,
    /// Bytes of files written.
    Unpack,
    /// Another install, download or Provisioning, or what an interrupted one left running, is
    /// waited for.
    Wait,
    /// The Prefix is being created.
    Prefix,
    /// The application's installer runs.
    Install,
}

impl Step {
    /// Every step progress is reported for.
    pub const ALL: [Step; 6] = [
        Step::Download,
        Step::Verify,
        Step::Unpack,
        Step::Wait,
        Step::Prefix,
        Step::Install,
    ];

    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Step::Download => "download",
            Step::Verify => "verify",
            Step::Unpack => "unpack",
            Step::Wait => "wait",
            Step::Prefix => "prefix",
            Step::Install => "install",
        }
    }
}

/// The progress of one step.
#[derive(Debug)]
pub struct Progress {
    step: Step,
    total: u64,
    done: u64,
    last: Option<(Instant, u64)>,
}

impl Progress {
    /// A step with `total` units of work; zero when the total is unknown.
    pub fn new(step: Step, total: u64) -> Self {
        Self {
            step,
            total,
            done: 0,
            last: None,
        }
    }

    /// Reports that `done` units are done, when a record is due.
    pub fn set(&mut self, done: u64, out: &mut Out) {
        self.done = done;
        let due = match self.last {
            None => true,
            Some((_, before)) if before == done => false,
            Some((at, before)) => {
                done.saturating_sub(before).saturating_mul(100) >= self.total.max(1)
                    || at.elapsed() >= INTERVAL
            }
        };
        if due {
            self.emit(out);
        }
    }

    /// Adds `more` units.
    pub fn add(&mut self, more: u64, out: &mut Out) {
        self.set(self.done.saturating_add(more), out);
    }

    /// Reports the last state if it was not reported yet.
    pub fn finish(&mut self, out: &mut Out) {
        if self.last.map(|(_, d)| d) != Some(self.done) {
            self.emit(out);
        }
    }

    fn emit(&mut self, out: &mut Out) {
        let mut record = Record::new(kind::PROGRESS)
            .field("step", self.step.name())
            .field("done", self.done.to_string());
        if self.total > 0 {
            record = record.field("total", self.total.to_string());
        }
        out.record(&record);
        self.last = Some((Instant::now(), self.done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{Line, parse_line};
    use std::sync::{Arc, Mutex};

    fn captured() -> (Out, Arc<Mutex<Vec<u8>>>) {
        #[derive(Clone)]
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buf = Arc::new(Mutex::new(Vec::new()));
        (Out::to(Box::new(Sink(Arc::clone(&buf)))), buf)
    }

    fn dones(buf: &Mutex<Vec<u8>>) -> Vec<u64> {
        String::from_utf8(buf.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter_map(|l| match parse_line(l) {
                Line::Record(r) => r.get("done").and_then(|d| d.parse().ok()),
                Line::Text(_) => None,
            })
            .collect()
    }

    #[test]
    fn reports_each_hundredth_and_the_end() {
        let (mut out, buf) = captured();
        let mut progress = Progress::new(Step::Unpack, 1000);
        for done in 0..=1000 {
            progress.set(done, &mut out);
        }
        progress.finish(&mut out);
        let dones = dones(&buf);
        assert_eq!(dones.first(), Some(&0));
        assert_eq!(dones.last(), Some(&1000));
        assert_eq!(dones.len(), 101, "{dones:?}");
    }

    #[test]
    fn the_end_is_reported_once() {
        let (mut out, buf) = captured();
        let mut progress = Progress::new(Step::Download, 0);
        progress.add(5, &mut out);
        progress.finish(&mut out);
        progress.finish(&mut out);
        assert_eq!(dones(&buf), [5]);
    }
}
