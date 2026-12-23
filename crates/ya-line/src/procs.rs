//! The process table, read from `/proc`.
//!
//! Membership of a Session is decided here and nowhere else: a process belongs to an
//! Environment's Session when its environment names exactly that Environment's Prefix in
//! `WINEPREFIX`, it runs one of Wine's own executables, and Provisioning did not start it. There
//! are no process-id files.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rustix::io::Errno;

use crate::explorer;

/// The variable Provisioning puts in the environment of every Wine process it starts, so that what
/// it runs, and what an interrupted run of it left, is never taken for a Session. The Supervisor's
/// read of the application's version through the wine server carries it too: a program of ya-line's
/// own beside the Session, not of it.
pub const PROVISIONING_MARK: &str = "YA_LINE_PROVISIONING";

/// One process seen in the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// Its process id.
    pub pid: u32,
    /// Its command name as the kernel reports it (`/proc/<pid>/comm`).
    pub comm: String,
    /// Whether Provisioning started it: it has [`PROVISIONING_MARK`] in its environment.
    pub provisioning: bool,
}

/// Every Wine process of a Prefix, the Session's and Provisioning's: its environment has
/// `WINEPREFIX` equal to `prefix`, byte for byte, and it runs one of Wine's own executables, a
/// loader or a wine server. A shell, ya-line itself or a Host program with that variable in its
/// environment is none of them. None when the process table cannot be read.
pub fn of_prefix(prefix: &Path) -> Vec<Process> {
    every_one_of(prefix).unwrap_or_default()
}

/// The processes of the Prefix's Session: its Wine processes that Provisioning did not start. None
/// when the process table cannot be read; where that must not pass for the end of the Session,
/// [`look`] tells the two apart.
pub fn members(prefix: &Path) -> Vec<Process> {
    look(prefix).unwrap_or_default()
}

/// The processes of the Prefix's Session as [`members`] gives them, or why they cannot be told: a
/// process that has as many files open as it may, for one, can read nothing of the table.
pub fn look(prefix: &Path) -> io::Result<Vec<Process>> {
    let mut found = every_one_of(prefix)?;
    found.retain(|p| !p.provisioning);
    Ok(found)
}

fn every_one_of(prefix: &Path) -> io::Result<Vec<Process>> {
    let wanted = prefix.as_os_str().as_bytes();
    let mut found = with_wine_prefix(Path::new("/proc"), |value| value == wanted)?;
    found.retain(|p| runs_wine(p.pid));
    Ok(found)
}

/// Whether a process runs one of Wine's own executables: its loader (`wine`, `wine64`,
/// `wine-preloader` and the like) or its server (`wineserver`). A Wine program's command name is
/// its Windows image, so the executable is what tells.
fn runs_wine(pid: u32) -> bool {
    fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|exe| exe.file_name().map(|n| n.as_bytes().starts_with(b"wine")))
        .unwrap_or(false)
}

/// Whether a process is a wine server: `wineserver`, or `wineserver64` as some distributions
/// name it.
pub fn is_wineserver(process: &Process) -> bool {
    process.comm.starts_with("wineserver")
}

/// The programs Wine runs of its own accord in a Prefix, beside its desktop, all of them in
/// `C:\windows\system32`: what manages its services, the programs of the services its setup
/// registers there (`wine.inf`), and the host of a console. Wine starts most services once a
/// program asks for them: LINE has it start `lsass.exe`, and the Stand-in does not.
pub const WINES_OWN: [&str; 11] = [
    "services.exe",
    "winedevice.exe",
    "plugplay.exe",
    "svchost.exe",
    "rpcss.exe",
    "lsass.exe",
    "spoolsv.exe",
    "termsv.exe",
    "winmgmt.exe",
    "wuauserv.exe",
    "conhost.exe",
];

/// Whether a process is one Wine runs of its own accord, and keeps for some seconds once the last
/// program has ended: the wine server, one of its services, or its desktop. One that cannot be
/// told, as a program that is just starting cannot, is none.
pub fn is_wines_own(process: &Process) -> bool {
    is_wineserver(process) || cmdline(process.pid).is_some_and(|line| names_wines_own(&line))
}

/// Whether a command line, as [`cmdline`] gives it, is that of a program Wine runs of its own
/// accord.
fn names_wines_own(cmdline: &[u8]) -> bool {
    let program = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    let program = program.to_ascii_lowercase();
    program
        .strip_prefix(br"c:\windows\system32\")
        .is_some_and(|image| WINES_OWN.iter().any(|own| own.as_bytes() == image))
        || explorer::read(cmdline) == Some(explorer::Asked::Desktop)
}

/// The processes whose `WINEPREFIX` begins with `start`, byte for byte: the Prefixes a name
/// begins, whether or not their directories exist yet. Any program counts, Wine's or not: such a
/// name is Provisioning's own, and a Wine program that is just starting may run a shell first.
pub fn members_of_prefixes_starting(start: &Path) -> Vec<Process> {
    let start = start.as_os_str().as_bytes();
    with_wine_prefix(Path::new("/proc"), |value| value.starts_with(start)).unwrap_or_default()
}

/// The processes of the process table, a directory such as `/proc`, that have `WINEPREFIX` in their
/// environment with a value `wanted` accepts, or why they cannot be told.
fn with_wine_prefix(table: &Path, wanted: impl Fn(&[u8]) -> bool) -> io::Result<Vec<Process>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(table)? {
        let entry = entry?;
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        let Some(env) = of_process(fs::read(entry.path().join("environ")))? else {
            continue;
        };
        if value_in(&env, "WINEPREFIX").is_some_and(&wanted) {
            let comm = of_process(fs::read(entry.path().join("comm")))?.unwrap_or_default();
            found.push(Process {
                pid,
                comm: String::from_utf8_lossy(&comm).trim_end().to_owned(),
                provisioning: value_in(&env, PROVISIONING_MARK).is_some(),
            });
        }
    }
    found.sort_by_key(|p| p.pid);
    Ok(found)
}

/// What a file of the table told of a process: `None` when it has ended or is another user's, and
/// an error when no process's could be read now.
fn of_process(read: io::Result<Vec<u8>>) -> io::Result<Option<Vec<u8>>> {
    match read {
        Ok(content) => Ok(Some(content)),
        Err(e) => match Errno::from_io_error(&e) {
            Some(Errno::MFILE | Errno::NFILE | Errno::NOMEM) => Err(e),
            _ => Ok(None),
        },
    }
}

/// Whether the process with this id has exactly `entry` (`NAME=value`) in its environment.
/// Processes that cannot be read, such as other users', do not have it.
pub fn environ_has(pid: u32, entry: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/environ"))
        .map(|env| env.split(|b| *b == 0).any(|e| e == entry))
        .unwrap_or(false)
}

/// The value of one variable in a process's environment.
pub fn environ_var(pid: u32, name: &str) -> Option<Vec<u8>> {
    let env = fs::read(format!("/proc/{pid}/environ")).ok()?;
    value_in(&env, name).map(<[u8]>::to_vec)
}

/// The values of `names` in a process's environment, in their order, read at once: `None` for one
/// it does not have. `None` when the environment cannot be read, as a process's that has ended.
pub fn environ_values(pid: u32, names: &[&str]) -> Option<Vec<Option<Vec<u8>>>> {
    let env = fs::read(format!("/proc/{pid}/environ")).ok()?;
    Some(
        names
            .iter()
            .map(|name| value_in(&env, name).map(<[u8]>::to_vec))
            .collect(),
    )
}

/// The value of one variable in an environment block (`NAME=value` entries, each ended by a NUL).
fn value_in<'a>(env: &'a [u8], name: &str) -> Option<&'a [u8]> {
    env.split(|b| *b == 0).find_map(|entry| {
        entry
            .strip_prefix(name.as_bytes())
            .and_then(|rest| rest.strip_prefix(b"="))
    })
}

/// Whether a process with this id exists now.
pub fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// The image name of a process: for a Wine program, the last part of the Windows path Wine puts
/// first in its command line, such as `stand-in.exe` from `C:\...\stand-in.exe`. The process's
/// own name is no guide, since a program that names its main thread renames the process.
pub fn image(pid: u32) -> Option<String> {
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let program = cmdline.split(|b| *b == 0).next()?;
    let program = String::from_utf8_lossy(program);
    program
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// A process's command line as `/proc/<pid>/cmdline` gives it: its arguments, each ended by a NUL.
pub fn cmdline(pid: u32) -> Option<Vec<u8>> {
    fs::read(format!("/proc/{pid}/cmdline")).ok()
}

/// When a process started, in clock ticks since the system booted (`/proc/<pid>/stat`, field 22):
/// with its id, what tells it from a later process that was given the same id.
pub fn start_time(pid: u32) -> Option<u64> {
    let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
    // The command name, field 2, is in parentheses and may hold spaces and parentheses itself.
    let after_name = &stat[stat.iter().rposition(|b| *b == b')')? + 1..];
    let fields = std::str::from_utf8(after_name).ok()?;
    // Field 3, the state, is the first after the name; field 22 is the 20th.
    fields.split_whitespace().nth(19)?.parse().ok()
}

/// Ends the process `pid` with SIGKILL, as Wine's `TerminateProcess` ends one, when it is still the
/// one that started at `start`; whether the signal was sent.
pub fn end_if_same(pid: u32, start: u64) -> bool {
    signal_if_same(pid, start, rustix::process::Signal::KILL)
}

/// Whether the process `pid` has mapped a file named `name`, without regard to ASCII case, as
/// `/proc/<pid>/maps` lists them.
pub fn has_mapped(pid: u32, name: &str) -> bool {
    let Ok(maps) = fs::read_to_string(format!("/proc/{pid}/maps")) else {
        return false;
    };
    maps.lines().any(|line| {
        line.rsplit('/')
            .next()
            .is_some_and(|file| line.contains('/') && file.eq_ignore_ascii_case(name))
    })
}

/// Stops the process `pid` (SIGSTOP) when it is still the one that started at `start`; whether the
/// signal was sent.
pub fn stop_if_same(pid: u32, start: u64) -> bool {
    signal_if_same(pid, start, rustix::process::Signal::STOP)
}

/// Lets the process `pid` go on (SIGCONT) when it is still the one that started at `start`.
pub fn resume_if_same(pid: u32, start: u64) -> bool {
    signal_if_same(pid, start, rustix::process::Signal::CONT)
}

fn signal_if_same(pid: u32, start: u64, signal: rustix::process::Signal) -> bool {
    if start_time(pid) != Some(start) {
        return false;
    }
    let Some(pid) = rustix::process::Pid::from_raw(pid as i32) else {
        return false;
    };
    rustix::process::kill_process(pid, signal).is_ok()
}

/// A path as bytes, for building environment entries.
pub fn bytes(path: &OsStr) -> &[u8] {
    path.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// What `look` returns once it equals `want`, or after two seconds whatever it returns then:
    /// a loaded machine may take a moment to show a new process.
    fn settled<T: PartialEq>(want: &T, look: impl Fn() -> T) -> T {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let seen = look();
            if seen == *want || Instant::now() > deadline {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A copy of `sleep` whose file name is that of one of Wine's executables.
    fn wine_named_sleep(dir: &Path) -> std::path::PathBuf {
        let sleep = ["/usr/bin/sleep", "/bin/sleep"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .expect("sleep");
        let copy = dir.join("wine-preloader");
        fs::copy(sleep, &copy).unwrap();
        copy
    }

    #[test]
    fn membership_is_an_exact_match_of_the_prefix_by_wines_own_processes() {
        let dir = tempfile::tempdir().unwrap();
        let wine = wine_named_sleep(dir.path());
        let prefix = dir.path().join("prefix");
        let spawn = |program: &Path, value: &Path, mark: bool| {
            let mut command = Command::new(program);
            command.arg("30").env("WINEPREFIX", value);
            if mark {
                command.env(PROVISIONING_MARK, "1");
            }
            // The copy was just written, while other tests' threads start programs.
            crate::control::spawn_written(&mut command).unwrap()
        };
        let mut member = spawn(&wine, &prefix, false);
        let mut provisioning = spawn(&wine, &prefix, true);
        let mut longer = spawn(&wine, &dir.path().join("prefix2"), false);
        let mut slash = spawn(&wine, &dir.path().join("prefix/"), false);
        // A shell or any other program with the Prefix in its environment, as one where a person
        // exported WINEPREFIX.
        let mut not_wine = spawn(Path::new("sleep"), &prefix, false);
        let mut want = vec![member.id(), provisioning.id()];
        want.sort_unstable();
        let all = settled(&want, || of_prefix(&prefix).iter().map(|p| p.pid).collect());
        let session = settled(&vec![member.id()], || {
            members(&prefix).iter().map(|p| p.pid).collect()
        });
        let others = [longer.id(), slash.id(), not_wine.id()];
        for child in [
            &mut member,
            &mut provisioning,
            &mut longer,
            &mut slash,
            &mut not_wine,
        ] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(all, want, "the others were {others:?}");
        assert_eq!(session, vec![member.id()]);
    }

    #[test]
    fn a_table_that_cannot_be_read_is_told_from_one_that_names_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let table = dir.path().join("proc");
        let look = || with_wine_prefix(&table, |_| true);
        assert!(look().is_err());
        fs::create_dir(&table).unwrap();
        assert_eq!(look().unwrap(), []);
        // A process that has ended, or is another user's, is not one of them; that no more files
        // can be opened says nothing of any.
        let refused = |errno: Errno| of_process(Err(errno.into()));
        assert_eq!(refused(Errno::SRCH).unwrap(), None);
        assert_eq!(refused(Errno::ACCESS).unwrap(), None);
        assert!(refused(Errno::MFILE).is_err());
    }

    #[test]
    fn what_wine_runs_of_its_own_accord_is_told_by_its_command_line() {
        for own in [
            &b"C:\\windows\\system32\\services.exe\0"[..],
            b"c:\\Windows\\System32\\WineDevice.exe\0",
            b"C:\\windows\\system32\\svchost.exe\0-k\0LocalServiceNetworkRestricted\0",
            // As Wine starts it for LINE.
            b"C:\\windows\\system32\\lsass.exe\0",
            b"C:\\windows\\system32\\explorer.exe\0/desktop\0",
        ] {
            assert!(names_wines_own(own), "{}", String::from_utf8_lossy(own));
        }
        for other in [
            &b"C:\\users\\user\\AppData\\Local\\LINE\\bin\\LINE.exe\0"[..],
            // Wine's file browser shows a folder, and its Notepad a file.
            b"C:\\windows\\system32\\explorer.exe\0/select,\0C:\\users\\user\\a.jpg\0",
            b"C:\\windows\\system32\\notepad.exe\0",
            // Another program that has the name of one of Wine's own.
            b"C:\\App\\services.exe\0",
            // A program that is just starting, and one that has no command line yet, or no more.
            b"/opt/wine/bin/wine\0C:\\App\\app.exe\0",
            b"",
        ] {
            let line = String::from_utf8_lossy(other);
            assert!(!names_wines_own(other), "{line}");
        }
        // The server is told by its name, and a process that has ended not at all.
        let server = Process {
            pid: u32::MAX,
            comm: "wineserver64".into(),
            provisioning: false,
        };
        assert!(is_wines_own(&server));
        let ended = Process {
            comm: "services.exe".into(),
            ..server
        };
        assert!(!is_wines_own(&ended));
    }

    #[test]
    fn prefixes_can_be_found_by_how_their_names_begin() {
        let dir = tempfile::tempdir().unwrap();
        let spawn = |value: &Path| {
            Command::new("sleep")
                .arg("30")
                .env("WINEPREFIX", value)
                .spawn()
                .unwrap()
        };
        // Neither Prefix directory exists: only the names count.
        let mut one = spawn(&dir.path().join("prefix.partial-1"));
        let mut two = spawn(&dir.path().join("prefix.partial-22"));
        let mut other = spawn(&dir.path().join("prefix"));
        let mut want = vec![one.id(), two.id()];
        want.sort_unstable();
        let start = dir.path().join("prefix.partial-");
        let pids = settled(&want, || {
            members_of_prefixes_starting(&start)
                .iter()
                .map(|p| p.pid)
                .collect()
        });
        for child in [&mut one, &mut two, &mut other] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(pids, want);
    }

    #[test]
    fn a_process_is_ended_only_while_it_is_the_one_that_started_then() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let start = start_time(pid).expect("a start time");
        // It started after this test's own process did.
        let own = start_time(std::process::id()).expect("this process's start time");
        assert!(own > 0 && start >= own, "{start} is not after {own}");
        // Until the child has started `sleep`, its command line is this test's.
        let line = settled(&true, || {
            cmdline(pid).is_some_and(|c| c.starts_with(b"sleep\0"))
        });
        assert!(line, "{:?}", cmdline(pid));
        assert_eq!(
            start_time(pid),
            Some(start),
            "starting a program does not change it"
        );
        // Another start time is another process that had the same id.
        assert!(!end_if_same(pid, start + 1));
        assert!(child.try_wait().unwrap().is_none(), "it still runs");
        assert!(end_if_same(pid, start));
        let status = child.wait().unwrap();
        use std::os::unix::process::ExitStatusExt as _;
        assert_eq!(status.signal(), Some(9));
        assert_eq!(start_time(pid), None);
        assert!(!end_if_same(pid, start), "it is gone");
        assert_eq!(start_time(u32::MAX), None);
    }

    #[test]
    fn a_mapped_file_is_found_by_its_name() {
        let own = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(has_mapped(own, &name));
        assert!(
            has_mapped(own, &name.to_uppercase()),
            "without regard to case"
        );
        assert!(!has_mapped(own, "kernel32.dll"));
        assert!(!has_mapped(u32::MAX, &name));
    }

    #[test]
    fn a_process_image_is_the_last_part_of_its_program() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let image = settled(&Some("sleep".to_owned()), || image(child.id()));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(image.as_deref(), Some("sleep"));
        assert_eq!(super::image(u32::MAX), None);
    }
}
