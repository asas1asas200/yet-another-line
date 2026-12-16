//! The Compatibility list (ticket 28) at the command seam, in Benches whose local HTTP server
//! stands in for the project's: what `yal compatibility fetch` and the Supervisor's daily fetch
//! send, which lists they take and which they ignore, the setting that turns fetching off, the
//! download page of a newer yal.
//!
//! The development build fetches from an address under `.invalid` (`crates/yal/build.rs`), which
//! only a mirror on this machine answers: the Bench's server, through `YAL_DOWNLOAD_MIRROR`. A
//! release build given no address never fetches, which the ignored test proves on the static
//! release build that `scripts/check` names in `YAL_STATIC_BINARY`.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::fixture::{LONG, get};
use common::stand_in::{eventually, finish};
use common::{Run, yal_binary};
use serde_json::{Value, json};
use yal::compatibility::{List, Time};
use yal::records::Record;

/// The address a development build fetches the list from.
const ADDRESS: &str = "https://compatibility.yal.invalid/compatibility-1.json";
/// Where the Bench's server serves it, as yal asks for it through the mirror.
const LIST_PATH: &str = "/compatibility.yal.invalid/compatibility-1.json";
/// The identifier of the pinned Runtime, which the Stand-in runs on in these tests.
const PINNED: &str = "kron4ek-11.21-wow64";
/// How long a Supervisor with no Session takes to end by itself, with a margin.
const IDLE_END: Duration = Duration::from_secs(40);

/// The time the built-in list was published, moved by `seconds`.
fn after_built_in(seconds: i64) -> String {
    let published = List::built_in().published.0;
    Time(published.checked_add_signed(seconds).expect("a time")).to_string()
}

/// A list of the schema yal reads, published at `published`, that knows the pinned Runtime and
/// says of the Stand-in's versions what `stand_in` says, and names `newest` yal when given.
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
        list["yal"] = json!({ "version": version, "download": download });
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

/// A Bench whose local server stands in for the project's, with a yal root inside.
struct Server {
    bench: Bench,
    root: PathBuf,
    binary: PathBuf,
}

impl Server {
    fn new() -> Self {
        Self::of(yal_binary())
    }

    fn of(binary: PathBuf) -> Self {
        let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http, Fake::Opener]))
            .expect("a Bench");
        let root = bench.dir().join("yal-root");
        Self {
            bench,
            root,
            binary,
        }
    }

    fn yal(&self, args: &[&str]) -> Run {
        let mut command: Command = self.bench.command(&self.binary);
        command.args(args).env("YAL_ROOT", &self.root);
        let finished = finish(command, LONG);
        let run = Run::from(std::process::Output {
            status: finished.status,
            stdout: finished.stdout.into_bytes(),
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        run
    }

    /// `yal compatibility`'s record.
    fn shown(&self) -> Record {
        let run = self.yal(&["compatibility"]);
        assert_eq!(run.status, 0, "{}", run.stdout);
        run.first("compatibility").clone()
    }

    /// `yal compatibility fetch`, which must succeed, and the record it ends with.
    fn fetch(&self) -> Record {
        let run = self.yal(&["compatibility", "fetch"]);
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
            .env("YAL_ROOT", &self.root);
        let finished = finish(command, IDLE_END);
        assert!(finished.status.success(), "{}", finished.stdout);
        fs::read_to_string(self.root.join("state/logs/default/session.log")).unwrap_or_default()
    }

    fn attempt_file(&self) -> PathBuf {
        self.root.join("cache/compatibility/fetch.toml")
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
/// query, and only the headers every client of yal sends alike.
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
        headers["user-agent"], "yal",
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
    let kept = s.root.join("cache/compatibility/list.json");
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
        "its schema, 2, is not one this yal understands",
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
    let run = s.yal(&["compatibility", "fetch"]);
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
    let run = s.yal(&["compatibility", "fetch"]);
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

    // One request for each attempt, each to the list's address: nothing followed elsewhere.
    let requests = s.requests();
    assert_eq!(requests.len(), 9, "{requests:#?}");
    assert_eq!(s.list_requests().len(), requests.len());
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn with_the_setting_off_no_request_is_made_and_with_it_on_the_supervisor_fetches_once_a_day() {
    let s = Server::new();
    s.serve(&newer_list());
    let set = s.yal(&["config", "set", "compatibility.fetch", "false"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    assert_eq!(get(&s.shown(), "fetch"), "off");
    let run = s.yal(&["compatibility", "fetch"]);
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
    let set = s.yal(&["config", "set", "compatibility.fetch", "true"]);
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
fn the_download_page_of_a_newer_yal_opens_in_the_browser_and_nothing_is_downloaded() {
    let s = Server::new();
    // The list this build carries names no newer yal, and so no page.
    let run = s.yal(&["compatibility", "open-download-page"]);
    assert_eq!(
        run.error_codes(),
        ["compatibility/open-failed"],
        "{}",
        run.stdout
    );

    let page = "https://yal.example/releases";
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

    let run = s.yal(&["compatibility", "open-download-page"]);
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

    // A list that names this yal's own version says nothing newer.
    s.serve(&list(
        &after_built_in(7200),
        json!([]),
        Some((env!("CARGO_PKG_VERSION"), page)),
    ));
    s.fetch();
    assert_eq!(get(&s.shown(), "newer"), "no");
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn a_development_build_without_a_mirror_asks_no_network_for_its_address() {
    // A Bench without its local server: nothing names a mirror.
    let bench = Bench::start(&Options::new(Kind::X11).only(&[])).expect("a Bench");
    let root = bench.dir().join("yal-root");
    let mut command: Command = bench.command(yal_binary());
    command
        .args(["compatibility", "fetch"])
        .env("YAL_ROOT", &root)
        .env_remove("YAL_DOWNLOAD_MIRROR");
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
        "compatibility.yal.invalid is under .invalid, which only a mirror answers (YAL_DOWNLOAD_MIRROR)"
    );
    bench.stop().expect("the Bench stops");
}

#[test]
#[ignore = "needs the static release build; scripts/check runs it with YAL_STATIC_BINARY set"]
fn a_release_build_given_no_address_never_fetches() {
    let binary = std::env::var_os("YAL_STATIC_BINARY").expect("YAL_STATIC_BINARY names the build");
    let s = Server::of(PathBuf::from(binary));
    // Served all the same: a request, were one made, would find it.
    s.serve(&newer_list());
    let shown = s.shown();
    assert_eq!(get(&shown, "address"), "", "{}", shown.to_line());
    assert_eq!(get(&shown, "fetch"), "unavailable");
    let run = s.yal(&["compatibility", "fetch"]);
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
