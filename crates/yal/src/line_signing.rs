//! Making LINE runnable under Wine (ticket 14, ADR 0008). LINE verifies the Authenticode
//! signatures of the Windows system libraries it loads, and Wine's carry none, so it refuses to
//! start. This signs the Runtime's libraries with a code-signing certificate yal keeps, so that
//! LINE finds a signature that chains to a root the Prefix trusts (the Provisioning step imports
//! the certificate there). LINE checks the copies Wine puts into the Prefix (`system32`), made when
//! the Prefix was, so the signed libraries are put in their place too. Only Wine's own files are
//! signed or replaced; LINE's are never touched (ADR 0002).
//!
//! The certificate's name is set to Microsoft's by the maintainer's decision (ADR 0008); LINE
//! checks only that a trusted signature is present, not who signed, so the name is not what makes
//! it work. The tools are `openssl` (the certificate) and `osslsigncode` (the signatures); a
//! failure names the tool and the kind of error only, never a path, so that logs hold no user
//! path.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::codes;
use crate::environment::find_ignore_case;
use crate::out::Failure;

/// The certificate's subject. The name is not what LINE checks (ADR 0008).
const SUBJECT: &str = "/C=US/O=Microsoft Corporation/CN=Microsoft Windows";
/// The description `osslsigncode` writes into each signature.
const SIGN_NAME: &str = "Microsoft Windows";
/// A library LINE checks: when it verifies against our certificate, the Runtime is signed.
const SENTINEL: &str = "crypt32.dll";
/// The certificate lasts far longer than any Runtime, so re-signing reuses it.
const DAYS: &str = "7300";
/// What Wine writes after the DOS header of each library of its own. It tells them from a native
/// library installed into the Prefix, which refreshing the Prefix leaves alone.
const BUILTIN_MARK: &[u8] = b"Wine builtin DLL";
/// How far into a file Wine's mark is looked for.
const MARK_WITHIN: u64 = 128;

/// yal's code-signing certificate, under the data directory so that it is stable across Runtime
/// changes: a Prefix that trusts it keeps working when a new Runtime is signed with it.
#[derive(Debug, Clone)]
pub struct Cert {
    pub pem: PathBuf,
    pub key: PathBuf,
    pub der: PathBuf,
    /// Its SHA-1 fingerprint, uppercase hexadecimal without separators.
    pub thumbprint: String,
}

/// Where the certificate is kept.
pub fn cert_dir(data: &Path) -> PathBuf {
    data.join("line-signing")
}

/// The fingerprint of the certificate yal keeps, read from the file it is cached in; `None` before
/// the certificate is made. A quick read, for the step's check.
pub fn stored_thumbprint(data: &Path) -> Option<String> {
    let text = fs::read_to_string(cert_dir(data).join("thumbprint")).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The directory of the Runtime's 64-bit Windows libraries (LINE is 64-bit), from its `wine`.
pub fn windows_dlls(wine: &Path) -> Option<PathBuf> {
    Some(wine.parent()?.parent()?.join("lib/wine/x86_64-windows"))
}

fn fail(reason: impl Into<String>) -> Failure {
    Failure::new(codes::PROVISION_LINE_FAILED, reason.into())
}

/// Runs a host tool and gives its standard output. A failure names the tool and the kind of error
/// only, never a path.
fn output_of(mut command: Command, program: &str) -> Result<Vec<u8>, Failure> {
    let output = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            fail(format!("{program} is not installed"))
        } else {
            fail(format!("{program} could not run: {}", e.kind()))
        }
    })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(fail(format!("{program} failed ({})", output.status)))
    }
}

/// Makes yal's certificate if it is not there yet, and gives it. The fingerprint is cached beside
/// it for the step's check to read without a tool.
pub fn ensure_cert(data: &Path) -> Result<Cert, Failure> {
    let dir = cert_dir(data);
    fs::create_dir_all(&dir).map_err(|e| fail(format!("the signing directory: {}", e.kind())))?;
    let (pem, key, der) = (
        dir.join("cert.pem"),
        dir.join("key.pem"),
        dir.join("cert.der"),
    );
    if !pem.exists() || !key.exists() {
        let mut c = Command::new("openssl");
        c.args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-days",
            DAYS,
            "-nodes",
            "-subj",
            SUBJECT,
            "-addext",
            "extendedKeyUsage=codeSigning",
            "-keyout",
        ])
        .arg(&key)
        .arg("-out")
        .arg(&pem);
        output_of(c, "openssl")?;
    }
    if !der.exists() {
        let mut c = Command::new("openssl");
        c.args(["x509", "-outform", "der", "-in"])
            .arg(&pem)
            .arg("-out")
            .arg(&der);
        output_of(c, "openssl")?;
    }
    let thumbprint = thumbprint(&pem)?;
    fs::write(dir.join("thumbprint"), &thumbprint)
        .map_err(|e| fail(format!("the fingerprint file: {}", e.kind())))?;
    Ok(Cert {
        pem,
        key,
        der,
        thumbprint,
    })
}

/// The SHA-1 fingerprint of the certificate, uppercase hexadecimal without the colons `openssl`
/// prints.
fn thumbprint(pem: &Path) -> Result<String, Failure> {
    let mut c = Command::new("openssl");
    c.args(["x509", "-noout", "-fingerprint", "-sha1", "-in"])
        .arg(pem);
    let out = output_of(c, "openssl")?;
    let text = String::from_utf8_lossy(&out);
    let hex = text
        .split('=')
        .nth(1)
        .ok_or_else(|| fail("openssl gave no fingerprint"))?;
    Ok(hex.trim().replace(':', "").to_ascii_uppercase())
}

/// Whether the Runtime's libraries carry a signature that chains to yal's certificate: told from
/// one library LINE checks. A Runtime that was replaced brings unsigned libraries, so this turns
/// false and the step signs again.
pub fn runtime_signed(wine: &Path, cert_pem: &Path) -> bool {
    let Some(sentinel) = windows_dlls(wine).map(|d| d.join(SENTINEL)) else {
        return false;
    };
    if !sentinel.exists() || !cert_pem.exists() {
        return false;
    }
    Command::new("osslsigncode")
        .arg("verify")
        .arg("-CAfile")
        .arg(cert_pem)
        .arg("-in")
        .arg(&sentinel)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Signs every Windows library of the Runtime with yal's certificate, and gives how many. Each is
/// signed to a draft beside it and renamed over it, so a process that has the old one mapped keeps
/// it and a new start gets the signed one.
pub fn sign_runtime(wine: &Path, cert: &Cert) -> Result<usize, Failure> {
    let dir =
        windows_dlls(wine).ok_or_else(|| fail("the Runtime's library directory was not found"))?;
    let mut signed = 0;
    for entry in
        fs::read_dir(&dir).map_err(|e| fail(format!("the Runtime's libraries: {}", e.kind())))?
    {
        let path = entry
            .map_err(|e| fail(format!("a Runtime library: {}", e.kind())))?
            .path();
        if is_library(&path) {
            sign_one(&path, cert)?;
            signed += 1;
        }
    }
    Ok(signed)
}

fn sign_one(dll: &Path, cert: &Cert) -> Result<(), Failure> {
    let draft = draft_of(dll);
    let mut c = Command::new("osslsigncode");
    c.arg("sign")
        .arg("-certs")
        .arg(&cert.pem)
        .arg("-key")
        .arg(&cert.key)
        .arg("-n")
        .arg(SIGN_NAME)
        .arg("-h")
        .arg("sha256")
        .arg("-in")
        .arg(dll)
        .arg("-out")
        .arg(&draft)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let result = output_of(c, "osslsigncode").and_then(|_| {
        fs::rename(&draft, dll)
            .map_err(|e| fail(format!("replacing a signed library: {}", e.kind())))
    });
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

/// The Prefix's folder of 64-bit system libraries, where Wine puts copies of the Runtime's.
pub fn prefix_system32(prefix: &Path) -> PathBuf {
    prefix.join("drive_c/windows/system32")
}

/// Whether the Prefix holds the Runtime's own file of a library LINE checks. Wine copies the
/// Runtime's libraries into the Prefix when it makes or updates it, and LINE checks those copies:
/// a copy made before the Runtime was signed carries no signature.
pub fn prefix_current(wine: &Path, prefix: &Path) -> bool {
    let Some(theirs) = windows_dlls(wine).map(|dir| dir.join(SENTINEL)) else {
        return false;
    };
    find_ignore_case(&prefix_system32(prefix), SENTINEL)
        .is_some_and(|ours| same_contents(&theirs, &ours))
}

/// Puts the Runtime's libraries in place of the Prefix's copies of them that differ, as Wine does
/// when it updates a Prefix, and gives how many. Only Wine's own libraries are replaced: a file
/// without Wine's mark, such as a native library installed into the Prefix, is left alone. Each is
/// copied to a draft beside the copy and renamed over it, so the copy keeps its name.
pub fn refresh_prefix(wine: &Path, prefix: &Path) -> Result<usize, Failure> {
    let dir =
        windows_dlls(wine).ok_or_else(|| fail("the Runtime's library directory was not found"))?;
    let copies: HashMap<String, PathBuf> = fs::read_dir(prefix_system32(prefix))
        .map_err(|e| fail(format!("the Prefix's libraries: {}", e.kind())))?
        .filter_map(Result::ok)
        .map(|e| {
            (
                e.file_name().to_string_lossy().to_ascii_lowercase(),
                e.path(),
            )
        })
        .collect();
    let mut refreshed = 0;
    for entry in
        fs::read_dir(&dir).map_err(|e| fail(format!("the Runtime's libraries: {}", e.kind())))?
    {
        let theirs = entry
            .map_err(|e| fail(format!("a Runtime library: {}", e.kind())))?
            .path();
        let name = theirs
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase());
        let Some(ours) = name.and_then(|n| copies.get(&n)) else {
            continue;
        };
        if is_library(&theirs) && is_wine_builtin(ours) && !same_contents(&theirs, ours) {
            replace_with(ours, &theirs)?;
            refreshed += 1;
        }
    }
    Ok(refreshed)
}

fn is_library(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
}

/// Whether the file carries Wine's mark near its start, as Wine's own libraries do.
fn is_wine_builtin(path: &Path) -> bool {
    let mut head = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MARK_WITHIN).read_to_end(&mut head))
        .is_ok_and(|_| head.windows(BUILTIN_MARK.len()).any(|w| w == BUILTIN_MARK))
}

/// Whether two files hold the same bytes; false when either cannot be read.
fn same_contents(a: &Path, b: &Path) -> bool {
    let same_length = match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len(),
        _ => false,
    };
    same_length && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Copies `source` over `target`, through a draft beside `target` renamed into place.
fn replace_with(target: &Path, source: &Path) -> Result<(), Failure> {
    let draft = draft_of(target);
    let result = fs::copy(source, &draft)
        .and_then(|_| fs::rename(&draft, target))
        .map_err(|e| fail(format!("refreshing a library of the Prefix: {}", e.kind())));
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

/// The draft a file is written to before it is renamed over the file.
fn draft_of(path: &Path) -> PathBuf {
    let mut draft = path.as_os_str().to_owned();
    draft.push(".signing");
    PathBuf::from(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_library_directory_is_beside_the_wine_binary() {
        let wine = Path::new("/runtimes/kron4ek/bin/wine");
        assert_eq!(
            windows_dlls(wine).unwrap(),
            Path::new("/runtimes/kron4ek/lib/wine/x86_64-windows")
        );
        assert_eq!(windows_dlls(Path::new("wine")), None);
    }

    /// A library as Wine writes its own: Wine's mark after the DOS header, then `tag`.
    fn builtin(tag: &str) -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(64, 0);
        bytes.extend_from_slice(BUILTIN_MARK);
        bytes.extend_from_slice(tag.as_bytes());
        bytes
    }

    /// A Runtime and a Prefix holding the given libraries, as (name, contents); gives the
    /// Runtime's `wine` and the Prefix.
    fn runtime_and_prefix(
        dir: &Path,
        runtime: &[(&str, &[u8])],
        prefix: &[(&str, &[u8])],
    ) -> (PathBuf, PathBuf) {
        let wine = dir.join("runtime/bin/wine");
        let dlls = windows_dlls(&wine).unwrap();
        fs::create_dir_all(&dlls).unwrap();
        for (name, bytes) in runtime {
            fs::write(dlls.join(name), bytes).unwrap();
        }
        let prefix_dir = dir.join("prefix");
        let system32 = prefix_system32(&prefix_dir);
        fs::create_dir_all(&system32).unwrap();
        for (name, bytes) in prefix {
            fs::write(system32.join(name), bytes).unwrap();
        }
        (wine, prefix_dir)
    }

    #[test]
    fn the_prefix_gets_the_signed_libraries_in_place_of_copies_made_before_signing() {
        let dir = tempfile::tempdir().unwrap();
        let (signed, unsigned) = (builtin("signed"), builtin("unsigned"));
        let (other, absent) = (builtin("other"), builtin("absent"));
        let (wine, prefix) = runtime_and_prefix(
            dir.path(),
            &[
                ("crypt32.dll", &signed),
                ("other.dll", &other),
                ("absent.dll", &absent),
                ("readme.txt", b"not a library"),
            ],
            &[("CRYPT32.dll", &unsigned), ("other.dll", &other)],
        );
        assert!(!prefix_current(&wine, &prefix));

        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 1);

        let system32 = prefix_system32(&prefix);
        assert_eq!(fs::read(system32.join("CRYPT32.dll")).unwrap(), signed);
        assert_eq!(fs::read(system32.join("other.dll")).unwrap(), other);
        assert!(prefix_current(&wine, &prefix));
        let mut names: Vec<_> = fs::read_dir(&system32)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["CRYPT32.dll", "other.dll"]);
        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 0);
    }

    #[test]
    fn a_library_that_is_not_wines_own_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let native = b"MZ a native library someone installed".to_vec();
        let (wine, prefix) = runtime_and_prefix(
            dir.path(),
            &[("crypt32.dll", &builtin("signed"))],
            &[("crypt32.dll", &native)],
        );
        assert_eq!(refresh_prefix(&wine, &prefix).unwrap(), 0);
        let copy = prefix_system32(&prefix).join("crypt32.dll");
        assert_eq!(fs::read(copy).unwrap(), native);
        assert!(!prefix_current(&wine, &prefix));
    }

    #[test]
    fn a_prefix_without_the_library_is_not_current() {
        let dir = tempfile::tempdir().unwrap();
        let (wine, prefix) =
            runtime_and_prefix(dir.path(), &[("crypt32.dll", &builtin("signed"))], &[]);
        assert!(!prefix_current(&wine, &prefix));
        assert!(!prefix_current(Path::new("wine"), &prefix));
    }

    #[test]
    fn the_stored_fingerprint_is_read_back_without_blanks() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(stored_thumbprint(dir.path()), None);
        let certs = cert_dir(dir.path());
        fs::create_dir_all(&certs).unwrap();
        fs::write(certs.join("thumbprint"), "ABCD1234\n").unwrap();
        assert_eq!(stored_thumbprint(dir.path()).as_deref(), Some("ABCD1234"));
    }
}
