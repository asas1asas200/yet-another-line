//! A local HTTP server that stands in for every download. It serves files from a directory,
//! answers single byte ranges, records every request, and can be told to misbehave.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::error::Result;
use crate::record::Recorder;

/// How the server misbehaves for one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Answer with this status and no body.
    Status(u16),
    /// Send this many body bytes, then drop the connection; once.
    CutAfter(u64),
    /// Ignore a `Range` header and send the whole file with 200, as some servers do.
    IgnoreRange,
    /// Answer 302 with this `Location`.
    Redirect(&'static str),
    /// Send the body at about this many bytes a second, so that a download can be watched. Once
    /// the trouble is cleared, the rest of a body under way goes out at once.
    Slow(u64),
}

/// The running server.
#[derive(Debug)]
pub struct HttpServer {
    port: u16,
    stop: Arc<AtomicBool>,
    trouble: Arc<Mutex<HashMap<String, Trouble>>>,
    thread: Option<JoinHandle<()>>,
}

impl HttpServer {
    /// Serves `root` on a free port of the loopback interface.
    pub fn start(root: &Path, recorder: Recorder) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let trouble = Arc::new(Mutex::new(HashMap::new()));
        let thread = {
            let (stop, trouble, root) = (Arc::clone(&stop), Arc::clone(&trouble), root.to_owned());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(stream) = stream else { continue };
                    let (root, trouble, recorder) =
                        (root.clone(), Arc::clone(&trouble), recorder.clone());
                    std::thread::spawn(move || {
                        let _ = serve(stream, &root, &trouble, &recorder);
                    });
                }
            })
        };
        Ok(Self {
            port,
            stop,
            trouble,
            thread: Some(thread),
        })
    }

    /// The server's address, such as `http://127.0.0.1:41234`.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Makes requests for `path` (as requested, starting with `/`) misbehave.
    pub fn trouble(&self, path: &str, trouble: Trouble) {
        if let Ok(mut t) = self.trouble.lock() {
            t.insert(path.to_owned(), trouble);
        }
    }

    /// Lets the server behave again for one path.
    pub fn clear_trouble(&self, path: &str) {
        if let Ok(mut t) = self.trouble.lock() {
            t.remove(path);
        }
    }

    /// Stops the server.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.halt();
    }
}

/// The file a request path names under `root`, refusing anything that would leave it.
fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let path = path.split('?').next().unwrap_or_default();
    let decoded = percent_decode(path)?;
    let mut out = root.to_owned();
    for part in Path::new(&decoded).components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::RootDir => {}
            _ => return None,
        }
    }
    Some(out)
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What a `Range` header asks of a file of `len` bytes (RFC 9110, section 14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// Nothing the server serves as a range: another unit, several ranges, or a malformed
    /// header. The whole file is sent.
    Whole,
    /// One range, first and last byte included.
    Part(u64, u64),
    /// A range that lies outside the file.
    Unsatisfiable,
}

fn range(header: &str, len: u64) -> Asked {
    let Some(spec) = header.trim().strip_prefix("bytes=") else {
        return Asked::Whole;
    };
    if spec.contains(',') {
        return Asked::Whole;
    }
    let Some((start, end)) = spec.trim().split_once('-') else {
        return Asked::Whole;
    };
    if start.is_empty() {
        // A suffix: the last END bytes.
        return match end.parse::<u64>() {
            Ok(0) => Asked::Unsatisfiable,
            Ok(_) if len == 0 => Asked::Unsatisfiable,
            Ok(n) => Asked::Part(len - n.min(len), len - 1),
            Err(_) => Asked::Whole,
        };
    }
    let Ok(start) = start.parse::<u64>() else {
        return Asked::Whole;
    };
    let end = if end.is_empty() {
        None
    } else {
        match end.parse::<u64>() {
            Ok(end) if end >= start => Some(end),
            _ => return Asked::Whole,
        }
    };
    if start >= len {
        return Asked::Unsatisfiable;
    }
    Asked::Part(start, end.map_or(len - 1, |e| e.min(len - 1)))
}

fn serve(
    mut stream: TcpStream,
    root: &Path,
    trouble: &Mutex<HashMap<String, Trouble>>,
    recorder: &Recorder,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut parts = request_line.split_whitespace();
    let (method, path) = (
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
    );
    let mut headers = Map::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(
                k.trim().to_ascii_lowercase(),
                Value::String(v.trim().to_owned()),
            );
        }
    }
    let planned = trouble.lock().ok().and_then(|t| t.get(&path).copied());
    let mut entry = json!({ "method": method, "path": path, "headers": headers });
    let respond = |stream: &mut TcpStream, status: u16, reason: &str, extra: &str| {
        write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nConnection: close\r\n{extra}\r\n"
        )
    };
    if let Some(Trouble::Status(code)) = planned {
        entry["status"] = json!(code);
        recorder.record(&entry);
        return respond(&mut stream, code, "Planned", "Content-Length: 0\r\n");
    }
    if let Some(Trouble::Redirect(location)) = planned {
        entry["status"] = json!(302);
        entry["location"] = json!(location);
        recorder.record(&entry);
        return respond(
            &mut stream,
            302,
            "Found",
            &format!("Location: {location}\r\nContent-Length: 0\r\n"),
        );
    }
    let file = resolve(root, &path).and_then(|p| File::open(p).ok().filter(|_| method != "POST"));
    let Some(mut file) = file.filter(|f| f.metadata().map(|m| m.is_file()).unwrap_or(false)) else {
        entry["status"] = json!(404);
        recorder.record(&entry);
        return respond(&mut stream, 404, "Not Found", "Content-Length: 0\r\n");
    };
    let len = file.metadata()?.len();
    let asked = match planned {
        Some(Trouble::IgnoreRange) => Asked::Whole,
        _ => headers
            .get("range")
            .and_then(Value::as_str)
            .map_or(Asked::Whole, |r| range(r, len)),
    };
    let (status, start, end) = match asked {
        Asked::Whole => (200, 0, len.saturating_sub(1)),
        Asked::Part(s, e) => (206, s, e),
        Asked::Unsatisfiable => {
            entry["status"] = json!(416);
            recorder.record(&entry);
            return respond(
                &mut stream,
                416,
                "Range Not Satisfiable",
                &format!("Content-Range: bytes */{len}\r\nContent-Length: 0\r\n"),
            );
        }
    };
    let body_len = if len == 0 { 0 } else { end - start + 1 };
    let mut extra = format!("Content-Length: {body_len}\r\nAccept-Ranges: bytes\r\n");
    if status == 206 {
        extra.push_str(&format!("Content-Range: bytes {start}-{end}/{len}\r\n"));
    }
    entry["status"] = json!(status);
    // A planned cut is spent only on a response that carries a body.
    let cut = match planned {
        Some(Trouble::CutAfter(n)) if method != "HEAD" => {
            if let Ok(mut t) = trouble.lock() {
                t.remove(&path);
            }
            Some(n)
        }
        _ => None,
    };
    entry["cut_after"] = json!(cut);
    recorder.record(&entry);
    respond(
        &mut stream,
        status,
        if status == 206 {
            "Partial Content"
        } else {
            "OK"
        },
        &extra,
    )?;
    if method == "HEAD" {
        return Ok(());
    }
    file.seek(SeekFrom::Start(start))?;
    let mut remaining = cut.map_or(body_len, |c| c.min(body_len));
    let mut rate = match planned {
        Some(Trouble::Slow(rate)) => Some(rate.max(1)),
        _ => None,
    };
    // A slow body goes out in tenths of a second's worth, each when its time has come.
    let chunk = rate.map_or(64 * 1024, |r| (r / 10).clamp(1, 64 * 1024));
    let mut buf = vec![0u8; usize::try_from(chunk).unwrap_or(64 * 1024)];
    let began = Instant::now();
    let mut sent = 0u64;
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        remaining -= n as u64;
        sent += n as u64;
        if let Some(bytes) = rate {
            let due = Duration::from_secs_f64(sent as f64 / bytes as f64);
            if let Some(early) = due.checked_sub(began.elapsed()) {
                std::thread::sleep(early);
            }
            let now = trouble.lock().ok().and_then(|t| t.get(&path).copied());
            rate = rate.filter(|_| now == planned);
        }
    }
    stream.flush()?;
    if cut.is_some() {
        let _ = stream.shutdown(Shutdown::Both);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read_as_rfc_9110_says() {
        assert_eq!(range("bytes=0-", 10), Asked::Part(0, 9));
        assert_eq!(range("bytes=4-6", 10), Asked::Part(4, 6));
        assert_eq!(range("bytes=4-99", 10), Asked::Part(4, 9));
        assert_eq!(range("bytes=-3", 10), Asked::Part(7, 9));
        assert_eq!(range("bytes=-30", 10), Asked::Part(0, 9));
        assert_eq!(range("bytes=10-", 10), Asked::Unsatisfiable);
        assert_eq!(range("bytes=-0", 10), Asked::Unsatisfiable);
        assert_eq!(range("bytes=0-1,4-5", 10), Asked::Whole);
        assert_eq!(range("lines=1-2", 10), Asked::Whole);
        assert_eq!(range("bytes=6-4", 10), Asked::Whole);
        assert_eq!(range("bytes=x-", 10), Asked::Whole);
    }

    #[test]
    fn paths_cannot_leave_the_root() {
        let root = Path::new("/srv");
        assert_eq!(
            resolve(root, "/a/b.txt"),
            Some(PathBuf::from("/srv/a/b.txt"))
        );
        assert_eq!(resolve(root, "/a/%2e%2e/b"), None);
        assert_eq!(resolve(root, "/../etc/passwd"), None);
        assert_eq!(resolve(root, "/a%20b?x=1"), Some(PathBuf::from("/srv/a b")));
    }
}
