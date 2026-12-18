//! What tells who the user is and which machine this is, taken out of text that may leave it
//! (ticket 31): the home path, the user's name and the host's name, each replaced by a placeholder
//! (`<home>`, `<user>`, `<host>`) wherever it occurs. The Diagnostic report goes through it whole,
//! and so does every line ya-line writes to its logs, which the report quotes.
//!
//! The text is read once, from the start: at each place, the longest name that matches there is
//! replaced, so a home path goes whole before the user name in it, and a placeholder written is
//! never read again. A name of three characters or more is replaced wherever it occurs, even inside
//! a longer word: a report that is harder to read is better than one that gives a name away. A
//! shorter one, which would take whole words apart, is replaced where it stands as a word of its
//! own. Host names match without regard to case, as the DNS compares them; the rest as written. A
//! host name that tells nothing of the machine, `localhost` or the distribution's own name as its
//! installer gives it (`fedora`, `debian`), is left, as replacing it would take the report's facts
//! apart. A record is redacted value by value ([`Redactor::apply_record`]), so that its kind and
//! keys stay readable whatever the names are.

use crate::records::Record;

/// The placeholder of a home path.
pub const HOME: &str = "<home>";
/// The placeholder of a user's name.
pub const USER: &str = "<user>";
/// The placeholder of a host's name.
pub const HOST: &str = "<host>";

/// A name shorter than this is replaced only where it stands as a word of its own.
const ANYWHERE_FROM: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Name {
    text: String,
    placeholder: &'static str,
    any_case: bool,
}

/// The names to take out of a text, and how.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redactor {
    /// Longest first.
    names: Vec<Name>,
}

impl Redactor {
    /// The names of this user and machine: the home path as `HOME` gives it, as it is once its
    /// links are followed, and as the user database gives it; the user's name as `USER` and
    /// `LOGNAME` give it and as the user database gives it for this process's user; and the host's
    /// name as the kernel gives it and as `/etc/hostname` and `HOSTNAME` give it, each with its
    /// first label alone too.
    pub fn current() -> Self {
        let mut homes = Vec::new();
        let mut users = Vec::new();
        // This process's environment and the one ya-line was launched with, which an AppImage's
        // start can change (its portable home among it).
        let mut environments: Vec<Vec<(std::ffi::OsString, std::ffi::OsString)>> =
            vec![std::env::vars_os().collect()];
        environments.push(crate::childenv::launch_environment());
        for environment in &environments {
            let value = |name: &str| {
                environment
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, v)| v.to_string_lossy().into_owned())
                    .filter(|v| !v.is_empty())
            };
            if let Some(home) = value("HOME") {
                homes.push(home);
            }
            users.extend(value("USER"));
            users.extend(value("LOGNAME"));
        }
        for home in homes.clone() {
            if let Ok(real) = std::fs::canonicalize(&home) {
                homes.push(real.to_string_lossy().into_owned());
            }
        }
        let uid = rustix::process::getuid().as_raw();
        let passwd = std::fs::read("/etc/passwd").unwrap_or_default();
        if let Some(entry) = user_entry(&String::from_utf8_lossy(&passwd), uid) {
            users.push(entry.name);
            users.extend(entry.real_name);
            homes.push(entry.home);
        }
        let mut hosts = vec![
            rustix::system::uname()
                .nodename()
                .to_string_lossy()
                .into_owned(),
        ];
        if let Ok(name) = std::fs::read("/etc/hostname") {
            hosts.push(String::from_utf8_lossy(&name).trim().to_owned());
        }
        if let Ok(name) = std::env::var("HOSTNAME") {
            hosts.push(name);
        }
        let distribution = std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
            .unwrap_or_default();
        Self::with_telling(&homes, &users, &hosts, &distribution_names(&distribution))
    }

    /// A redactor of these homes, user names and host names; each host name with its first label
    /// alone too. Empty names, and a home that is the root directory, are left out: they would
    /// take everything, or every path, apart.
    pub fn with(homes: &[String], users: &[String], hosts: &[String]) -> Self {
        Self::with_telling(homes, users, hosts, &[])
    }

    /// [`Redactor::with`], leaving out the user and host names that tell nothing of the user or
    /// the machine: `localhost`, the kernel's `(none)`, `root`, and `distribution`'s own names, which
    /// its installer gives a machine that was given none, or a user database's default account.
    fn with_telling(
        homes: &[String],
        users: &[String],
        hosts: &[String],
        distribution: &[String],
    ) -> Self {
        let mut names: Vec<Name> = Vec::new();
        let mut add = |text: &str, placeholder: &'static str, any_case: bool| {
            let text = text.trim_end_matches('/');
            if text.is_empty() || text.chars().all(|c| c == '/') {
                return;
            }
            match names.iter_mut().find(|n| n.text == text) {
                // One name of two kinds: matched without regard to case when either kind is.
                Some(name) => name.any_case |= any_case,
                None => names.push(Name {
                    text: text.to_owned(),
                    placeholder,
                    any_case,
                }),
            }
        };
        for home in homes {
            add(home, HOME, false);
            // As Wine's programs write it, on its drive Z: (`Z:\home\someone`).
            add(&home.replace('/', "\\"), HOME, false);
        }
        let telling = |name: &str| {
            let lower = name.to_ascii_lowercase();
            !["localhost", "localhost.localdomain", "(none)", "root"].contains(&lower.as_str())
                && !distribution.iter().any(|d| d.eq_ignore_ascii_case(name))
        };
        for user in users {
            let user = user.trim();
            if telling(user) {
                add(user, USER, false);
            }
        }
        for host in hosts {
            let host = host.trim();
            if telling(host) {
                add(host, HOST, true);
            }
            if let Some((first, _)) = host.split_once('.')
                && telling(first)
            {
                add(first, HOST, true);
            }
        }
        names.sort_by(|a, b| b.text.len().cmp(&a.text.len()).then(a.text.cmp(&b.text)));
        Self { names }
    }

    /// `record` with every value redacted, its kind and keys as they are.
    pub fn apply_record(&self, record: &Record) -> Record {
        let mut redacted = Record::new(record.kind());
        for (key, value) in record.fields() {
            redacted.push(key, self.apply(value));
        }
        redacted
    }

    /// `text` with every name replaced by its placeholder.
    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        'scan: while at < text.len() {
            for name in &self.names {
                if matches_at(text, at, name) {
                    out.push_str(name.placeholder);
                    at += name.text.len();
                    continue 'scan;
                }
            }
            // One character, whole.
            let next = text[at..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[at..at + next]);
            at += next;
        }
        out
    }
}

/// Whether `name` stands in `text` at byte `at`, as it is to be matched there.
fn matches_at(text: &str, at: usize, name: &Name) -> bool {
    let end = at + name.text.len();
    let Some(here) = text.get(at..end) else {
        return false;
    };
    let same = if name.any_case {
        here.eq_ignore_ascii_case(&name.text)
    } else {
        here == name.text
    };
    if !same {
        return false;
    }
    if name.text.chars().count() >= ANYWHERE_FROM {
        return true;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let before = text[..at].chars().next_back().is_some_and(word);
    let after = text[end..].chars().next().is_some_and(word);
    !before && !after
}

/// What the user database says of a user.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UserEntry {
    name: String,
    /// The real name, the first of the comment's comma-separated fields, when there is one.
    real_name: Option<String>,
    home: String,
}

/// The entry of the user `uid` in a user database in the `/etc/passwd` format.
fn user_entry(passwd: &str, uid: u32) -> Option<UserEntry> {
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.len() >= 7 && fields[2].parse::<u32>().ok() == Some(uid)).then(|| UserEntry {
            name: fields[0].to_owned(),
            real_name: fields[4]
                .split(',')
                .next()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
            home: fields[5].to_owned(),
        })
    })
}

/// The distribution's own names in its `os-release`: `ID` and `NAME`, which its installer may give
/// a machine as its host name.
fn distribution_names(os_release: &str) -> Vec<String> {
    os_release
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            ["ID", "NAME"]
                .contains(&key)
                .then(|| value.trim().trim_matches('"').trim_matches('\'').to_owned())
        })
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redactor() -> Redactor {
        Redactor::with(
            &["/home/qzalice".into(), "/data/users/qzalice/".into()],
            &["qzalice".into()],
            &["qzlaptop.example.org".into()],
        )
    }

    #[test]
    fn the_home_goes_whole_before_the_name_in_it_and_every_name_wherever_it_occurs() {
        let r = redactor();
        assert_eq!(
            r.apply("/home/qzalice/.local/share/ya-line and /data/users/qzalice/x"),
            "<home>/.local/share/ya-line and <home>/x"
        );
        assert_eq!(r.apply("user=qzalice"), "user=<user>");
        // Inside a longer word too: a name of three characters or more goes wherever it is.
        assert_eq!(r.apply("qzalice2 runs"), "<user>2 runs");
        // Host names without regard to case, and their first label alone.
        assert_eq!(
            r.apply("QZLAPTOP.example.org and qzlaptop said"),
            "<host> and <host> said"
        );
        // A path that only starts as the home does goes as well: taking too much is safe.
        assert_eq!(r.apply("/home/qzalicex"), "<home>x");
    }

    #[test]
    fn a_placeholder_is_never_read_again() {
        // A user named after a placeholder's word.
        let r = Redactor::with(&["/home/home".into()], &["home".into()], &["user".into()]);
        assert_eq!(
            r.apply("/home/home and home and user"),
            "<home> and <user> and <host>"
        );
    }

    #[test]
    fn a_short_name_goes_only_as_a_word_of_its_own() {
        let r = Redactor::with(&[], &["al".into()], &["db".into()]);
        assert_eq!(
            r.apply("al runs already on db, dbus"),
            "<user> runs already on <host>, dbus"
        );
        assert_eq!(r.apply("al_x al-x"), "al_x <user>-x");
    }

    #[test]
    fn empty_names_and_the_root_directory_take_nothing_apart() {
        let r = Redactor::with(
            &["/".into(), String::new()],
            &[String::new()],
            &[String::new()],
        );
        assert_eq!(r.apply("/usr/bin and more"), "/usr/bin and more");
    }

    #[test]
    fn text_outside_the_ascii_range_stays_whole() {
        let r = redactor();
        assert_eq!(r.apply("ユーザー qzalice 名前"), "ユーザー <user> 名前");
    }

    #[test]
    fn the_user_database_gives_the_name_real_name_and_home_of_a_user_id() {
        let passwd = "root:x:0:0:root:/root:/bin/sh\n\
                      qzalice:x:1000:1000:Qz Alice,,,:/home/qzalice:/bin/sh\n\
                      qzbob:x:1001:1001::/home/qzbob:/bin/sh\n";
        assert_eq!(
            user_entry(passwd, 1000),
            Some(UserEntry {
                name: "qzalice".into(),
                real_name: Some("Qz Alice".into()),
                home: "/home/qzalice".into(),
            })
        );
        assert_eq!(user_entry(passwd, 1001).unwrap().real_name, None);
        assert_eq!(user_entry(passwd, 1002), None);
    }

    #[test]
    fn host_names_that_tell_nothing_of_the_machine_are_left() {
        let distribution = distribution_names("NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=41\n");
        assert_eq!(distribution, ["Fedora Linux", "fedora"]);
        let r = Redactor::with_telling(&[], &[], &["fedora".into()], &distribution);
        assert_eq!(
            r.apply("Distribution: Fedora Linux 41"),
            "Distribution: Fedora Linux 41"
        );
        for host in ["localhost", "localhost.localdomain", "(none)"] {
            let r = Redactor::with(&[], &[], &[host.into()]);
            assert_eq!(
                r.apply("unknown (none) on localhost"),
                "unknown (none) on localhost"
            );
        }
    }

    #[test]
    fn a_record_keeps_its_kind_and_keys_whatever_the_names_are() {
        // A user named as a key is: "time" and "event" stay keys.
        let r = Redactor::with(&[], &["tim".into(), "event".into()], &[]);
        let record = Record::new("session")
            .field("event", "tim started")
            .field("time", "2026-12-17T01:02:03Z");
        let redacted = r.apply_record(&record);
        assert_eq!(
            redacted.to_line(),
            "@@session event=\"<user> started\" time=2026-12-17T01:02:03Z"
        );
    }

    #[test]
    fn a_default_accounts_names_that_tell_nothing_are_left() {
        // Ubuntu's images name their first account `ubuntu`, its real name `Ubuntu`.
        let distribution = distribution_names("NAME=\"Ubuntu\"\nID=ubuntu\n");
        let r = Redactor::with_telling(
            &["/home/ubuntu".into()],
            &["ubuntu".into(), "Ubuntu".into(), "root".into()],
            &[],
            &distribution,
        );
        assert_eq!(
            r.apply("Ubuntu 24.04 in /home/ubuntu/x, root@x"),
            "Ubuntu 24.04 in <home>/x, root@x"
        );
    }

    #[test]
    fn a_home_goes_as_wines_drive_z_writes_it_too() {
        let r = Redactor::with(&["/home/qz.alice".into()], &["qzalice".into()], &[]);
        assert_eq!(
            r.apply(r"Z:\home\qz.alice\Documents"),
            r"Z:<home>\Documents"
        );
    }

    #[test]
    fn a_name_that_is_both_a_user_and_a_host_matches_without_regard_to_case() {
        let r = Redactor::with(&[], &["qzbox".into()], &["qzbox".into()]);
        assert_eq!(r.apply("QZBOX and qzbox"), "<user> and <user>");
    }
}
