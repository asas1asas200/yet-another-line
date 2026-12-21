//! Downloads that resume, report progress and are verified against a SHA-256 before anything
//! uses them.
//!
//! A download goes to `<name>.part` in the download directory and is renamed to `<name>` only
//! once its checksum matches. An interrupted download is continued with a range request; a server
//! that ignores the range sends the whole file again. A mirror (`YA_LINE_DOWNLOAD_MIRROR`, see
//! [`crate::http`]) serves it as well as the original address: the checksum is verified all the
//! same.
//!
//! Two downloads of one file at once would write the same `.part`: a caller holds a lock
//! ([`one_at_a_time`]) from before the download until it has taken the file away.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::codes::{self, Code};
use crate::http::{self, Redirects};
use crate::out::{Failure, Out};
use crate::progress::{Progress, Step};

const CHUNK: usize = 64 * 1024;

/// What to download.
#[derive(Debug, Clone, Copy)]
pub struct Download<'a> {
    /// The address, `https://` only.
    pub url: &'a str,
    /// The expected SHA-256, lowercase hexadecimal.
    pub sha256: &'a str,
    /// The expected size: no more is accepted.
    pub size: u64,
}

impl Download<'_> {
    /// The file name it is kept under: the checksum's start and the address's last segment, so
    /// files of different builds never mix.
    fn file_name(&self) -> String {
        let last = self
            .url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with('.'))
            .unwrap_or("download");
        let safe: String = last
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{}-{safe}", &self.sha256[..16.min(self.sha256.len())])
    }
}

/// The codes a download's failures are reported with.
#[derive(Debug, Clone, Copy)]
pub struct Codes {
    /// The transfer failed.
    pub failed: Code,
    /// What arrived is not the file the checksum names, so it was discarded.
    pub mismatch: Code,
    /// The file could not be written where it goes.
    pub cache: Code,
}

/// The codes of a download into the download directory, as of a Runtime.
pub const DOWNLOADS: Codes = Codes {
    failed: codes::RUNTIME_DOWNLOAD_FAILED,
    mismatch: codes::RUNTIME_CHECKSUM_MISMATCH,
    cache: codes::DOWNLOAD_CACHE_FAILED,
};

impl Codes {
    fn failed(&self, reason: impl Into<String>) -> Failure {
        Failure::new(self.failed, reason)
    }

    fn mismatch(&self, reason: impl Into<String>) -> Failure {
        Failure::new(self.mismatch, reason)
    }

    /// A failure of where the file goes rather than of the transfer.
    fn cache(&self, path: &Path, e: &std::io::Error) -> Failure {
        Failure::new(self.cache, format!("{}: {e}", path.display()))
    }
}

/// Holds the lock at `path` for as long as the file given lives. While another process holds it,
/// this one reports that it waits ([`Step::Wait`]), and waits. A lock that cannot be made or taken
/// fails with `code`.
pub fn one_at_a_time(path: &Path, code: Code, out: &mut Out) -> Result<File, Failure> {
    let failed =
        |path: &Path, e: std::io::Error| Failure::new(code, format!("{}: {e}", path.display()));
    let folder = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder).map_err(|e| failed(folder, e))?;
    // Opened without truncating, so that a run that changes nothing leaves even the lock untouched.
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(|e| failed(path, e))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            Progress::new(Step::Wait, 0).set(0, out);
            lock.lock().map_err(|e| failed(path, e))?;
        }
        Err(fs::TryLockError::Error(e)) => return Err(failed(path, e)),
    }
    Ok(lock)
}

/// Downloads into `dir` and verifies the result; returns the complete file. A complete file left
/// by an earlier run is verified and used without downloading again.
pub fn fetch(download: &Download<'_>, dir: &Path, out: &mut Out) -> Result<PathBuf, Failure> {
    fs::create_dir_all(dir).map_err(|e| DOWNLOADS.cache(dir, &e))?;
    let name = download.file_name();
    let complete = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    fetch_as(download, &complete, &part, DOWNLOADS, out)?;
    Ok(complete)
}

/// Downloads to `part`, verifies it and renames it to `complete`, reporting failures with `codes`.
/// A complete file left by an earlier run is verified and used without downloading again.
pub fn fetch_as(
    download: &Download<'_>,
    complete: &Path,
    part: &Path,
    codes: Codes,
    out: &mut Out,
) -> Result<(), Failure> {
    if complete.is_file() {
        if digest_of(complete, codes, out)? == download.sha256 {
            return Ok(());
        }
        let _ = fs::remove_file(complete);
    }
    let mirror = http::mirror();
    let url = http::mirrored(download.url, mirror.as_deref()).map_err(|e| codes.failed(e))?;
    let mut restarted = false;
    loop {
        match transfer(download, &url, mirror.as_deref(), part, codes, out)? {
            Transfer::Done => break,
            // The server could not continue the partial file; start once from the beginning.
            Transfer::Restart if !restarted => {
                restarted = true;
                fs::remove_file(part).map_err(|e| codes.cache(part, &e))?;
            }
            Transfer::Restart => return Err(codes.failed("the server cannot resume the download")),
        }
    }
    let actual = digest_of(part, codes, out)?;
    if actual != download.sha256 {
        let _ = fs::remove_file(part);
        return Err(codes.mismatch(format!(
            "expected SHA-256 {}, got {actual}",
            download.sha256
        )));
    }
    fs::rename(part, complete).map_err(|e| codes.cache(complete, &e))?;
    Ok(())
}

enum Transfer {
    Done,
    Restart,
}

/// Fetches the rest of `part` from `url`, the download's address or the `mirror`'s for it.
fn transfer(
    download: &Download<'_>,
    url: &str,
    mirror: Option<&str>,
    part: &Path,
    codes: Codes,
    out: &mut Out,
) -> Result<Transfer, Failure> {
    let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if have > 0 && download.size == have {
        return Ok(Transfer::Done);
    }
    let agent = http::agent(url, Redirects::Follow).map_err(|e| codes.failed(e))?;
    let mut request = agent.get(url);
    if have > 0 {
        request = request.set("Range", &format!("bytes={have}-"));
    }
    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(416, _)) if have > 0 => return Ok(Transfer::Restart),
        Err(ureq::Error::Status(code, response)) => {
            return Err(codes.failed(http::refused(
                code,
                response.status_text(),
                download.url,
                mirror,
            )));
        }
        Err(ureq::Error::Transport(e)) => return Err(codes.failed(http::unanswered(&e, url))),
    };
    // What the server says it sends: all of it arriving short of the download's size is the whole
    // of another file, not a transfer cut short.
    let length: Option<u64> = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse().ok());
    let start = match response.status() {
        206 => {
            let range = response.header("Content-Range").unwrap_or_default();
            if !range.starts_with(&format!("bytes {have}-")) {
                return Ok(Transfer::Restart);
            }
            have
        }
        _ => 0,
    };
    let total = download.size;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(start == 0)
        .append(start > 0)
        .open(part)
        .map_err(|e| codes.cache(part, &e))?;
    let mut progress = Progress::new(Step::Download, total);
    progress.set(start, out);
    let mut body = response.into_reader();
    let mut buf = vec![0; CHUNK];
    let mut done = start;
    loop {
        let n = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let _ = file.flush();
                progress.finish(out);
                return Err(codes.failed(format!("the transfer stopped after {done} bytes: {e}")));
            }
        };
        file.write_all(&buf[..n])
            .map_err(|e| codes.cache(part, &e))?;
        done += n as u64;
        if done > total {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(codes.mismatch(format!(
                "the server sent more than the expected {total} bytes"
            )));
        }
        progress.set(done, out);
    }
    file.sync_all().map_err(|e| codes.cache(part, &e))?;
    progress.finish(out);
    if done < total {
        if length.is_some_and(|length| start + length == done) {
            // Kept, it would be resumed with the rest of the right file after it.
            drop(file);
            let _ = fs::remove_file(part);
            return Err(codes.mismatch(format!(
                "the server's file has {done} bytes, not the expected {total}"
            )));
        }
        return Err(codes.failed(format!("the transfer ended after {done} of {total} bytes")));
    }
    Ok(Transfer::Done)
}

/// Whether the archive at `path`, such as the one the full AppImage carries, is the one `download`
/// names: its SHA-256, read with the same progress as a download kept from before; an error when
/// it cannot be read.
pub fn verified(download: &Download<'_>, path: &Path, out: &mut Out) -> Result<bool, Failure> {
    Ok(path.is_file() && digest_of(path, DOWNLOADS, out)? == download.sha256)
}

/// The SHA-256 of a file, reporting progress as `verify`.
fn digest_of(path: &Path, codes: Codes, out: &mut Out) -> Result<String, Failure> {
    let mut file = File::open(path).map_err(|e| codes.cache(path, &e))?;
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut progress = Progress::new(Step::Verify, total);
    let mut hasher = Sha256::new();
    let mut buf = vec![0; CHUNK];
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(codes.cache(path, &e)),
        };
        hasher.update(&buf[..n]);
        progress.add(n as u64, out);
    }
    progress.finish(out);
    Ok(hex(&hasher.finalize()))
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_carry_the_checksum_and_stay_inside_the_directory() {
        let d = Download {
            url: "https://example.org/a/../wine-1.0.tar.xz",
            sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            size: 1,
        };
        assert_eq!(d.file_name(), "0123456789abcdef-wine-1.0.tar.xz");
        let odd = Download {
            url: "https://example.org/..",
            ..d
        };
        assert_eq!(odd.file_name(), "0123456789abcdef-download");
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0, 15, 255]), "000fff");
    }
}
