//! The Compatibility list (ticket 28) at the command seam, in Benches whose local HTTP server
//! stands in for the project's: what `ya-line compatibility fetch` and the Supervisor's daily fetch
//! send, which lists they take and which they ignore, the setting that turns fetching off, the
//! download page of a newer ya-line, and, with the Stand-in on the pinned Runtime in an X11 Bench,
//! the application's version as it is read at each Session's start and end and judged by the list:
//! nothing of that depends on the kind of Bench, whose Sessions `session.rs` runs in both. The
//! Stand-in comes installed there, from the prepared Environment (`docs/checks.md`).
//!
//! The development build fetches from an address under `.invalid` (`crates/ya-line/build.rs`),
//! which only a mirror on this machine answers: the Bench's server, through
//! `YA_LINE_DOWNLOAD_MIRROR`. A release build given no address never fetches, which the ignored
//! test proves on the static release build that `scripts/check` names in `YA_LINE_STATIC_BINARY`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::fixture::{Fixture, LONG, get};
use common::stand_in::{SOON, eventually, finish};
use common::{Run, ya_line_binary};
use serde_json::{Value, json};
use ya_line::compatibility::{List, Time};
use ya_line::records::Record;

/// The address a development build fetches the list from.
const ADDRESS: &str = "https://compatibility.ya-line.invalid/compatibility-1.json";
/// Where the Bench's server serves it, as ya-line asks for it through the mirror.
const LIST_PATH: &str = "/compatibility.ya-line.invalid/compatibility-1.json";
/// The identifier of the pinned Runtime, which the Stand-in runs on in these tests.
const PINNED: &str = "kron4ek-11.21-wow64-ya-line3";
/// How long a Supervisor with no Session takes to end by itself, with a margin.
const IDLE_END: Duration = Duration::from_secs(40);

/// The time the built-in list was published, moved by `seconds`.
fn after_built_in(seconds: i64) -> String {
    let published = List::built_in().published.0;
    Time(published.checked_add_signed(seconds).expect("a time")).to_string()
}

/// A list of the schema ya-line reads, published at `published`, that knows the pinned Runtime and
/// says of the Stand-in's versions what `stand_in` says, and names `newest` ya-line when given.
fn list(published: &str, stand_in: Value, newest: Option<(&str, &str)>) -> String {
    let built_in = List::built_in();
    let pin = built_in
        .runtimes
        .iter()
        .find(|r| r.id == PINNED)
        .expect("the built-in list knows the pinned Runtime");
    let mut list = json!({
        "schema": 1,
        "published": published,
        "recommended": PINNED,
        "runtimes": [{
            "id": pin.id, "wine": pin.wine, "url": pin.url, "sha256": pin.sha256,
            "size": pin.size, "unpacked": pin.unpacked, "root": pin.root,
        }],
        "applications": { "line": [], "stand-in": stand_in },
    });
    if let Some((version, download)) = newest {
        list["ya-line"] = json!({ "version": version, "download": download });
    }
    list.to_string()
}

/// A list newer than the built-in one that says nothing new of any version.
fn newer_list() -> String {
    list(
        &after_built_in(3600),
        json!([{ "version": "1.0.0", "status": { PINNED: "works" } }]),
        None,
    )
}

/// A Bench whose local server stands in for the project's, with a ya-line root inside.
struct Server {
    bench: Bench,
    root: PathBuf,
    binary: PathBuf,
}

impl Server {
    fn new() -> Self {
        Self::of(ya_line_binary())
    }

    fn of(binary: PathBuf) -> Self {
        let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http, Fake::Opener]))
            .expect("a Bench");
        let root = bench.dir().join("ya-line-root");
        common::acknowledge_notice(&root);
        Self {
            bench,
            root,
            binary,
        }
    }

    fn ya_line(&self, args: &[&str]) -> Run {
        let mut command: Command = self.bench.command(&self.binary);
        command.args(args).env("YA_LINE_ROOT", &self.root);
        let finished = finish(command, LONG);
        let run = Run::from(std::process::Output {
            status: finished.status,
            stdout: finished.stdout.into_bytes(),
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        run
    }

    /// `ya-line compatibility`'s record.
    fn shown(&self) -> Record {
        let run = self.ya_line(&["compatibility"]);
        assert_eq!(run.status, 0, "{}", run.stdout);
        run.first("compatibility").clone()
    }

    /// `ya-line compatibility fetch`, which must succeed, and the record it ends with.
    fn fetch(&self) -> Record {
        let run = self.ya_line(&["compatibility", "fetch"]);
        assert_eq!(run.status, 0, "{}", run.stdout);
        run.first("compatibility").clone()
    }

    /// Serves `text` as the project's list.
    fn serve(&self, text: &str) {
        let served = self.bench.www().join(LIST_PATH.trim_start_matches('/'));
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        fs::write(served, text).expect("the list is served");
    }

    /// Serves no list at all.
    fn serve_none(&self) {
        let _ = fs::remove_file(self.bench.www().join(LIST_PATH.trim_start_matches('/')));
    }

    /// Every request the Bench's server received.
    fn requests(&self) -> Vec<Value> {
        self.bench.recorded(Fake::Http)
    }

    /// The requests for the list.
    fn list_requests(&self) -> Vec<Value> {
        self.requests()
            .into_iter()
            .filter(|r| r["path"].as_str().is_some_and(|p| p.starts_with(LIST_PATH)))
            .collect()
    }

    /// Runs a Supervisor with no Session until it ends by itself, and gives the session log it
    /// wrote.
    fn supervise(&self) -> String {
        let mut command: Command = self.bench.command(&self.binary);
        command
            .args(["supervise", "--environment", "default"])
            .env("YA_LINE_ROOT", &self.root);
        let finished = finish(command, IDLE_END);
        assert!(finished.status.success(), "{}", finished.stdout);
        fs::read_to_string(self.root.join("state/logs/default/session.log")).unwrap_or_default()
    }

    fn attempt_file(&self) -> PathBuf {
        self.root.join("cache/compatibility/fetch-1.toml")
    }
}

/// The records of kind `session` with `event=compatibility` in a session log.
fn compatibility_events(log: &str) -> Vec<Record> {
    log.lines()
        .filter_map(Record::parse)
        .filter(|r| r.is("session") && r.get("event") == Some("compatibility"))
        .collect()
}

/// A request that tells the server nothing of who sent it: one GET of the list's address, with no
/// query, and only the headers every client of ya-line sends alike.
fn assert_anonymous(request: &Value) {
    assert_eq!(request["method"], "GET", "{request}");
    assert_eq!(
        request["path"], LIST_PATH,
        "no query, no other path: {request}"
    );
    let headers = request["headers"].as_object().expect("headers");
    let mut names: Vec<&str> = headers.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "host", "user-agent"], "{request}");
    assert_eq!(
        headers["user-agent"], "ya-line",
        "a generic client name: {request}"
    );
    assert_eq!(headers["accept"], "*/*", "{request}");
}

#[test]
fn a_fetch_the_user_asks_for_is_one_get_that_carries_nothing_that_identifies_them() {
    let s = Server::new();
    let before = s.shown();
    assert_eq!(
        get(&before, "address"),
        ADDRESS,
        "these tests need a development build, which fetches from {ADDRESS}: {}",
        before.to_line()
    );
    assert_eq!(get(&before, "fetch"), "on");
    assert_eq!(get(&before, "source"), "built-in");
    assert_eq!(
        get(&before, "published"),
        List::built_in().published.to_string()
    );
    assert_eq!(get(&before, "checked"), "");
    assert_eq!(get(&before, "outcome"), "");
    // Nothing is fetched until it is asked for.
    assert!(s.requests().is_empty(), "{:#?}", s.requests());

    s.serve(&newer_list());
    let fetched = s.fetch();
    assert_eq!(get(&fetched, "outcome"), "updated", "{}", fetched.to_line());
    assert_eq!(get(&fetched, "source"), "fetched");
    assert_eq!(get(&fetched, "published"), after_built_in(3600));
    assert_ne!(get(&fetched, "checked"), "");
    let requests = s.requests();
    assert_eq!(requests.len(), 1, "one request: {requests:#?}");
    assert_anonymous(&requests[0]);

    // Asked again, it asks again, whenever the last fetch was; the same list is not newer.
    let again = s.fetch();
    assert_eq!(get(&again, "outcome"), "not-newer", "{}", again.to_line());
    assert!(
        get(&again, "reason").contains("not later than the list in use (fetched"),
        "{}",
        again.to_line()
    );
    assert_eq!(get(&again, "source"), "fetched");
    let requests = s.requests();
    assert_eq!(requests.len(), 2, "{requests:#?}");
    assert_anonymous(&requests[1]);
    // Nothing in the second tells it from the first, such as a tag the server gave out.
    assert_eq!(requests[0]["headers"], requests[1]["headers"]);
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn a_list_that_cannot_be_used_or_is_not_newer_is_ignored_and_the_reason_noted() {
    let s = Server::new();
    let kept = s.root.join("cache/compatibility/list-1.json");
    let ignored = |text: &str, outcome: &str, why: &str| {
        s.serve(text);
        let record = s.fetch();
        assert_eq!(get(&record, "outcome"), outcome, "{}", record.to_line());
        assert!(
            get(&record, "reason").contains(why),
            "{} lacks {why:?}",
            record.to_line()
        );
        record
    };
    let stand_in = json!([{ "version": "1.0.0", "status": { PINNED: "works" } }]);
    let older = list(&after_built_in(-86_400), stand_in.clone(), None);
    let record = ignored(
        &older,
        "not-newer",
        "not later than the list in use (built-in",
    );
    assert_eq!(get(&record, "source"), "built-in");
    assert!(!kept.exists(), "an older list was kept");
    ignored("{ this is not JSON", "unusable", "it is not JSON");
    let newer = newer_list();
    ignored(
        &newer.replace("\"schema\":1", "\"schema\":2"),
        "unusable",
        "its schema, 2, is not one this ya-line understands",
    );
    ignored(
        &newer.replace(
            &format!("\"recommended\":\"{PINNED}\""),
            "\"recommended\":\"elsewhere\"",
        ),
        "unusable",
        "the recommended Runtime \"elsewhere\" is not listed",
    );
    let ahead = Time(Time::now().0 + 3 * 86_400).to_string();
    ignored(
        &list(&ahead, stand_in, None),
        "unusable",
        "ahead of this computer's clock",
    );
    assert!(!kept.exists(), "a list that cannot be used was kept");
    assert_eq!(get(&s.shown(), "source"), "built-in");

    // No list at all, and a redirect, which is not followed: failures, with their codes.
    s.serve_none();
    let run = s.ya_line(&["compatibility", "fetch"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/fetch-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(get(run.first("error"), "reason"), "the server answered 404");
    assert_eq!(get(run.first("compatibility"), "outcome"), "failed");
    s.serve(&newer);
    s.bench.http_trouble(
        LIST_PATH,
        Trouble::Redirect("https://elsewhere.example/list.json"),
    );
    let run = s.ya_line(&["compatibility", "fetch"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/fetch-failed"],
        "{}",
        run.stdout
    );
    assert!(
        get(run.first("error"), "reason").contains("a redirect"),
        "{}",
        run.stdout
    );
    s.bench.http_clear_trouble(LIST_PATH);

    // A newer list is taken; a list that cannot be used after it leaves it in use.
    let record = s.fetch();
    assert_eq!(get(&record, "outcome"), "updated", "{}", record.to_line());
    ignored("[]", "unusable", "not a JSON object");
    let shown = s.shown();
    assert_eq!(get(&shown, "source"), "fetched");
    assert_eq!(get(&shown, "published"), after_built_in(3600));
    assert_eq!(get(&shown, "outcome"), "unusable");

    // A newer list that cannot be kept, a directory standing where the kept copy goes, fails with
    // the cache's code and a reason that names the kind of error, never the file.
    let kept_text = fs::read_to_string(&kept).expect("the kept copy");
    fs::remove_file(&kept).expect("the kept copy goes");
    fs::create_dir(&kept).expect("a directory in its place");
    s.serve(&list(
        &after_built_in(7200),
        json!([{ "version": "1.0.0", "status": { PINNED: "works" } }]),
        None,
    ));
    let run = s.ya_line(&["compatibility", "fetch"]);
    assert_eq!(
        run.error_codes(),
        ["download/cache-failed"],
        "{}",
        run.stdout
    );
    let reason = get(run.first("error"), "reason");
    assert!(
        reason.starts_with("the list could not be kept in the cache") && !reason.contains('/'),
        "{reason}"
    );
    assert_eq!(get(run.first("compatibility"), "outcome"), "unkept");
    let noted = fs::read_to_string(s.attempt_file()).expect("the attempt is noted");
    assert!(!noted.contains(&*s.root.to_string_lossy()), "{noted}");
    fs::remove_dir(&kept).expect("the directory goes");
    fs::write(&kept, kept_text).expect("the kept copy again");

    // One request for each attempt, each to the list's address: nothing followed elsewhere.
    let requests = s.requests();
    assert_eq!(requests.len(), 10, "{requests:#?}");
    assert_eq!(s.list_requests().len(), requests.len());
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn with_the_setting_off_no_request_is_made_and_with_it_on_the_supervisor_fetches_once_a_day() {
    let s = Server::new();
    s.serve(&newer_list());
    let set = s.ya_line(&["config", "set", "compatibility.fetch", "false"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    assert_eq!(get(&s.shown(), "fetch"), "off");
    let run = s.ya_line(&["compatibility", "fetch"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/fetch-off"],
        "{}",
        run.stdout
    );
    let log = s.supervise();
    let events = compatibility_events(&log);
    assert_eq!(events.len(), 1, "{log}");
    assert_eq!(get(&events[0], "fetch"), "off");
    assert!(s.requests().is_empty(), "{:#?}", s.requests());

    // On, a Supervisor fetches as it starts, which the server sees.
    let set = s.ya_line(&["config", "set", "compatibility.fetch", "true"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let log = s.supervise();
    let events = compatibility_events(&log);
    assert_eq!(events.len(), 2, "{log}");
    assert_eq!(get(&events[0], "fetch"), "on");
    assert_eq!(get(&events[1], "outcome"), "updated", "{log}");
    assert_eq!(s.list_requests().len(), 1);
    assert_anonymous(&s.list_requests()[0]);
    assert_eq!(get(&s.shown(), "source"), "fetched");

    // The next Supervisor of the day does not.
    let log = s.supervise();
    assert_eq!(compatibility_events(&log).len(), 1, "{log}");
    assert_eq!(s.list_requests().len(), 1);

    // A day after the last attempt began, it does again.
    let attempt = fs::read_to_string(s.attempt_file()).expect("the attempt is noted");
    let began = get_toml(&attempt, "began");
    let day_before = Time(Time::parse(&began).expect("a time").0 - 86_400).to_string();
    fs::write(s.attempt_file(), attempt.replace(&began, &day_before)).expect("rewritten");
    let log = s.supervise();
    let events = compatibility_events(&log);
    assert_eq!(events.len(), 2, "{log}");
    assert_eq!(get(&events[1], "outcome"), "not-newer", "{log}");
    assert_eq!(s.list_requests().len(), 2);
    assert_eq!(s.requests().len(), 2, "{:#?}", s.requests());
    s.bench.stop().expect("the Bench stops");
}

/// The text value of `key` in a TOML document of one table.
fn get_toml(text: &str, key: &str) -> String {
    let doc: toml_edit::DocumentMut = text.parse().expect("TOML");
    doc[key].as_str().expect("text").to_owned()
}

#[test]
fn the_download_page_of_a_newer_ya_line_opens_in_the_browser_and_nothing_is_downloaded() {
    let s = Server::new();
    // The list this build carries names no newer ya-line, and so no page.
    let run = s.ya_line(&["compatibility", "open-download-page"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/open-failed"],
        "{}",
        run.stdout
    );
    let status = s.ya_line(&["status"]);
    assert_eq!(get(status.first("status"), "ya-line.newer"), "");

    let page = "https://ya-line.example/releases";
    s.serve(&list(
        &after_built_in(3600),
        json!([]),
        Some(("99.0.0", page)),
    ));
    s.fetch();
    let shown = s.shown();
    assert_eq!(
        (
            get(&shown, "newest"),
            get(&shown, "newer"),
            get(&shown, "download")
        ),
        ("99.0.0", "yes", page)
    );
    let status = s.ya_line(&["status"]);
    let status = status.first("status");
    assert_eq!(get(status, "ya-line.newest"), "99.0.0");
    assert_eq!(get(status, "ya-line.newer"), "yes");

    let run = s.ya_line(&["compatibility", "open-download-page"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("compatibility"), "opened"), page);
    let opened = eventually("the opener to be called", || {
        let opened = s.bench.opened();
        (!opened.is_empty()).then_some(opened)
    });
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(opened[0].args, [page]);
    // Nothing but the list was asked of any server: the user downloads from the page.
    assert_eq!(s.requests().len(), 1, "{:#?}", s.requests());

    // A list that names this ya-line's own version says nothing newer.
    s.serve(&list(
        &after_built_in(7200),
        json!([]),
        Some((env!("CARGO_PKG_VERSION"), page)),
    ));
    s.fetch();
    assert_eq!(get(&s.shown(), "newer"), "no");
    let status = s.ya_line(&["status"]);
    assert_eq!(get(status.first("status"), "ya-line.newer"), "no");
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn a_development_build_without_a_mirror_asks_no_network_for_its_address() {
    // A Bench without its local server: nothing names a mirror.
    let bench = Bench::start(&Options::new(Kind::X11).only(&[])).expect("a Bench");
    let root = bench.dir().join("ya-line-root");
    let mut command: Command = bench.command(ya_line_binary());
    command
        .args(["compatibility", "fetch"])
        .env("YA_LINE_ROOT", &root)
        .env_remove("YA_LINE_DOWNLOAD_MIRROR");
    let finished = finish(command, LONG);
    let run = Run::from(std::process::Output {
        status: finished.status,
        stdout: finished.stdout.into_bytes(),
        stderr: Vec::new(),
    });
    run.assert_exit_matches_errors();
    assert_eq!(
        run.error_codes(),
        ["compatibility/fetch-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(
        get(run.first("error"), "reason"),
        "compatibility.ya-line.invalid is under .invalid, which only a mirror answers (YA_LINE_DOWNLOAD_MIRROR)"
    );
    bench.stop().expect("the Bench stops");
}

#[test]
#[ignore = "needs the static release build; scripts/check runs it with YA_LINE_STATIC_BINARY set"]
fn a_release_build_given_no_address_never_fetches() {
    let binary =
        std::env::var_os("YA_LINE_STATIC_BINARY").expect("YA_LINE_STATIC_BINARY names the build");
    let s = Server::of(PathBuf::from(binary));
    // Served all the same: a request, were one made, would find it.
    s.serve(&newer_list());
    let shown = s.shown();
    assert_eq!(get(&shown, "address"), "", "{}", shown.to_line());
    assert_eq!(get(&shown, "fetch"), "unavailable");
    let run = s.ya_line(&["compatibility", "fetch"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/no-address"],
        "{}",
        run.stdout
    );
    let log = s.supervise();
    let events = compatibility_events(&log);
    assert_eq!(events.len(), 1, "{log}");
    assert_eq!(get(&events[0], "fetch"), "unavailable");
    assert!(s.requests().is_empty(), "{:#?}", s.requests());
    assert!(!s.attempt_file().exists());
    s.bench.stop().expect("the Bench stops");
}

/// Writes the application's version into the registry of `f`'s Prefix through Wine, as an update
/// that the application installs while it runs, or while it does not, would; marked as ya-line's
/// own programs are, so that it is no member of the Session. Waits for the program, and for the
/// wine server it started when no Session ran, so that the registry files have it.
fn set_version(f: &Fixture, wine: &Path, version: &str) {
    let key = format!("HKCU\\{}", f.profile.version.registry_key);
    let mut command = f.bench.command(wine);
    command
        .args(["reg", "add", &key, "/v", &f.profile.version.registry_value])
        .args(["/t", "REG_SZ", "/d", version, "/f"])
        .env("WINEPREFIX", f.prefix())
        .env("WINEDEBUG", "-all")
        .env(ya_line::procs::PROVISIONING_MARK, "1");
    let finished = finish(command, SOON);
    assert!(finished.status.success(), "reg add: {}", finished.stdout);
}

/// The `session` records with `event=version` of the session logs, the earlier ones first.
fn version_events(f: &Fixture) -> Vec<Record> {
    let dir = f.root.join("state/logs/default");
    let mut text = String::new();
    for name in (1..10)
        .rev()
        .map(|i| format!("session.{i}.log"))
        .chain(["session.log".to_owned()])
    {
        text.push_str(&fs::read_to_string(dir.join(name)).unwrap_or_default());
    }
    text.lines()
        .filter_map(Record::parse)
        .filter(|r| r.is("session") && r.get("event") == Some("version"))
        .collect()
}

#[test]
fn the_version_is_read_as_each_session_starts_and_ends_in_an_x11_bench() {
    // From the prepared Environment: the test reads the version as Sessions start and end, the
    // list's requests and Doctor's findings, and nothing a first install leaves. Its Provisioning
    // comes before the list is served, which changes nothing: no Provisioning asks for the list.
    let f = Fixture::prepared(Kind::X11);
    let serve = |text: &str| {
        let served = f.bench.www().join(LIST_PATH.trim_start_matches('/'));
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        fs::write(served, text).expect("the list is served");
    };
    let list_requests = || {
        f.bench
            .recorded(Fake::Http)
            .into_iter()
            .filter(|r| r["path"] == LIST_PATH)
            .count()
    };
    // The project says the Stand-in 1.0.0 works on the pinned Runtime, 2.0.0 does not and to wait
    // for a fix, and nothing of 3.0.0.
    serve(&list(
        &after_built_in(3600),
        json!([
            { "version": "1.0.0", "status": { PINNED: "works" } },
            { "version": "2.0.0", "status": { PINNED: "broken" }, "advisory": "wait" },
        ]),
        Some(("99.0.0", "https://ya-line.example/releases")),
    ));
    let wine = PathBuf::from(
        f.ya_line(&["runtime", "list"])
            .of_kind("runtime")
            .into_iter()
            .find(|r| get(r, "selected") == "yes")
            .map(|r| get(r, "path").to_owned())
            .expect("the selected Runtime"),
    );

    // The first Supervisor fetches the list as it starts.
    f.succeed(&["start"]);
    eventually("the Supervisor's fetch to end", || {
        f.log()
            .contains("event=compatibility outcome=updated")
            .then_some(())
    });
    let status = f.status_until("ya-line.newest", "99.0.0");
    assert_eq!(get(&status, "application.version"), "1.0.0");
    assert_eq!(get(&status, "application.compatibility"), "works");
    assert_eq!(get(&status, "application.advisory"), "");
    assert_eq!(get(&status, "ya-line.newer"), "yes");

    // The Stand-in updates itself: the new version takes effect as it starts again.
    f.ask("update 2.0.0");
    f.succeed(&["stop"]);
    f.succeed(&["start"]);
    // The status right after the start tells the version the Session runs.
    let status = f.status();
    assert_eq!(
        (
            get(&status, "application.version"),
            get(&status, "application.compatibility"),
            get(&status, "application.advisory")
        ),
        ("2.0.0", "broken", "wait"),
        "{}",
        status.to_line()
    );
    let events = version_events(&f);
    let last = events.last().expect("the change was noted");
    assert_eq!(
        (
            get(last, "read"),
            get(last, "version"),
            get(last, "previous"),
            get(last, "compatibility"),
            get(last, "advisory")
        ),
        ("start", "2.0.0", "1.0.0", "broken", "wait"),
        "{}",
        f.log()
    );
    // Doctor, while the Session runs, tells of the version the Supervisor read, as the status
    // does: the registry files may still hold the one before.
    let doctor = f.ya_line(&["doctor"]);
    let running = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/compatibility")
        .unwrap_or_else(|| panic!("no environment/compatibility in:\n{}", doctor.stdout))
        .clone();
    assert_eq!(
        (get(&running, "version"), get(&running, "status")),
        ("2.0.0", "broken"),
        "{}",
        running.to_line()
    );
    // Only the first Supervisor of the day fetched.
    assert_eq!(list_requests(), 1);

    // An update installed while it runs is read as the Session ends, when the wine server has
    // written the registry out.
    set_version(&f, &wine, "3.0.0");
    f.succeed(&["stop"]);
    let last = version_events(&f).pop().expect("a change");
    assert_eq!(
        (
            get(&last, "read"),
            get(&last, "version"),
            get(&last, "previous"),
            get(&last, "compatibility")
        ),
        ("end", "3.0.0", "2.0.0", "untested"),
        "{}",
        f.log()
    );
    let status = f.status();
    assert_eq!(get(&status, "application.version"), "3.0.0");
    assert_eq!(get(&status, "application.compatibility"), "untested");
    assert_eq!(get(&status, "application.advisory"), "");

    // Doctor tells the version's status and the list's age.
    let doctor = f.ya_line(&["doctor"]);
    let finding = |code: &str| -> Record {
        doctor
            .of_kind("check")
            .into_iter()
            .find(|r| get(r, "code") == code)
            .unwrap_or_else(|| panic!("no {code} in:\n{}", doctor.stdout))
            .clone()
    };
    let version = finding("environment/compatibility");
    assert_eq!(get(&version, "result"), "unknown", "{}", version.to_line());
    assert_eq!(get(&version, "status"), "untested");
    assert_eq!(get(&version, "version"), "3.0.0");
    assert_eq!(get(&version, "runtime"), PINNED);
    let list_check = finding("environment/compatibility-list");
    assert_eq!(
        get(&list_check, "result"),
        "passed",
        "{}",
        list_check.to_line()
    );
    assert_eq!(get(&list_check, "source"), "fetched");
    assert_eq!(get(&list_check, "published"), after_built_in(3600));
    // The age of the list in use, the one published an hour after the built-in one: in the hour
    // after a day of the built-in one's ends, the two are a day apart.
    let published = List::built_in()
        .published
        .0
        .checked_add_signed(3600)
        .expect("a time");
    let age = Time(published).days_until(Time::now()).to_string();
    assert_eq!(get(&list_check, "age"), age);

    // A version known not to work fails Doctor's check with the list's advice.
    set_version(&f, &wine, "2.0.0");
    eventually("the wine server to write the registry out", || {
        ya_line::procs::of_prefix(&f.prefix())
            .is_empty()
            .then_some(())
    });
    let doctor = f.ya_line(&["doctor"]);
    let version = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/compatibility")
        .expect("the check")
        .clone();
    assert_eq!(
        (
            get(&version, "result"),
            get(&version, "status"),
            get(&version, "advisory")
        ),
        ("failed", "broken", "wait"),
        "{}",
        version.to_line()
    );
    assert!(get(&version, "finding").contains("wait for a fix"));
    assert_ne!(get(&version, "remedy"), "");
    let status = f.status();
    assert_eq!(get(&status, "application.compatibility"), "broken");

    // A day later, the next Supervisor fetches again: the same list is not newer.
    let attempt_file = f.root.join("cache/compatibility/fetch-1.toml");
    let attempt = fs::read_to_string(&attempt_file).expect("the attempt is noted");
    let began = get_toml(&attempt, "began");
    let day_before = Time(Time::parse(&began).expect("a time").0 - 86_400).to_string();
    fs::write(&attempt_file, attempt.replace(&began, &day_before)).expect("rewritten");
    f.succeed(&["start"]);
    eventually("the Supervisor's fetch to end", || {
        f.log()
            .contains("event=compatibility outcome=not-newer")
            .then_some(())
    });
    assert_eq!(list_requests(), 2);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}
