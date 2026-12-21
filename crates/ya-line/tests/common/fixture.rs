//! A Bench that serves the pinned Runtime, the Stand-in's installer and the fonts ya-line offers, with a
//! ya-line root inside, for tests that run Sessions of the Stand-in through ya-line's commands and
//! talk to it.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use bench::{Bench, Kind, Options};
use serde_json::Value;
use ya_line::profile::Profile;
use ya_line::records::Record;
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

use super::Run;
use super::prepared::Files;
use super::stand_in::{SOON, assets, built, eventually, finish};

/// The address the Stand-in's profile downloads its installer from.
const INSTALLER: &str = "stand-in.ya-line.invalid/stand-in-setup.exe";
/// How long a command that may provision may take.
pub const LONG: Duration = Duration::from_secs(300);

/// With this variable naming a folder, each Fixture's Supervisors write their Popup watch's looks
/// there, a file each Bench (`YA_LINE_POPUP_WATCH_RECORDS`), for a run's decisions to be
/// replayed: `YA_LINE_TEST_WATCH_RECORDS=DIR scripts/check --test notifications`.
pub const WATCH_RECORDS_VAR: &str = "YA_LINE_TEST_WATCH_RECORDS";

/// The value of `key` in `record`; empty when it has none.
pub fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// Serves each font ya-line offers from `bench`'s HTTP server, as installing downloads those that
/// cover what no font of the Host covers (`fonts.download`, `docs/fonts.md`). The server serves the
/// path it is asked for decoded. The small fonts are copies, which a test may replace with a file
/// of its own; the large one is a link to the test asset, which no test writes.
pub fn serve_fonts(bench: &Bench) {
    for offer in ya_line::fonts::OFFERS {
        let name = offer.url.rsplit('/').next().expect("a file name");
        let asset = assets().join(name);
        assert!(
            asset.is_file(),
            "{} is missing: run scripts/fetch-test-assets",
            asset.display()
        );
        let path = offer
            .url
            .trim_start_matches("https://")
            .replace("%5B", "[")
            .replace("%5D", "]");
        assert!(
            !path.contains('%'),
            "{path}: an escape this does not decode"
        );
        let served = bench.www().join(path);
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        if offer.size > 4_000_000 {
            std::os::unix::fs::symlink(&asset, &served).expect("the font is served");
        } else {
            fs::copy(&asset, &served).expect("the font is served");
        }
    }
}

/// The fonts the tests know, those of the check container (`container/check.Dockerfile`), by how
/// the names of their families begin.
const KNOWN_FONTS: [&str; 5] = [
    "Noto Sans CJK",
    "Noto Serif CJK",
    "DejaVu ",
    "Noto Color Emoji",
    "Symbola",
];

/// Has the programs of `bench` see the fonts the tests know and no other of this machine's, which
/// would decide what ya-line downloads and what stands in for Windows' fonts: the user's own
/// fontconfig settings hide the rest. A desktop's own Bench keeps its desktop's fonts. Does nothing
/// the second time.
pub(super) fn known_fonts_alone(bench: &Bench) {
    let settings = bench.home().join(".config/fontconfig/conf.d");
    let file = settings.join("10-known-fonts.conf");
    if !matches!(bench.kind(), Kind::X11 | Kind::Sway) || file.exists() {
        return;
    }
    let listed = bench
        .command("fc-list")
        .args(["--format", "%{file}\t%{family}\n"])
        .output()
        .expect("fc-list runs");
    assert!(listed.status.success(), "fc-list: {listed:?}");
    let text = String::from_utf8_lossy(&listed.stdout);
    // A file can hold several faces, one of them known.
    let (known, others): (Vec<_>, Vec<_>) = text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .partition(|(_, families)| {
            families
                .split(',')
                .any(|family| KNOWN_FONTS.iter().any(|known| family.starts_with(known)))
        });
    let known: BTreeSet<&str> = known.into_iter().map(|(file, _)| file).collect();
    let hidden: BTreeSet<&str> = others
        .into_iter()
        .map(|(file, _)| file)
        .filter(|file| !known.contains(file))
        .collect();
    let globs: String = hidden
        .iter()
        .map(|file| file.replace('&', "&amp;").replace('<', "&lt;"))
        .map(|file| format!("<glob>{file}</glob>\n"))
        .collect();
    fs::create_dir_all(&settings).expect("the user's fontconfig folder");
    fs::write(
        file,
        format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n\
             <fontconfig><selectfont><rejectfont>\n{globs}</rejectfont></selectfont></fontconfig>\n"
        ),
    )
    .expect("the user's fontconfig settings");
}

/// Serves the pinned Runtime's archive, the Stand-in's installer and the fonts ya-line offers from
/// `bench`'s HTTP server, where ya-line's downloads go through the mirror the Bench names.
pub fn serve_assets(bench: &Bench) {
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    let pin = manifest.recommended();
    let archive = assets().join(pin.url.rsplit('/').next().expect("a file name"));
    assert!(
        archive.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        archive.display()
    );
    let served = bench.www().join(pin.url.trim_start_matches("https://"));
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    std::os::unix::fs::symlink(&archive, &served).expect("the archive is served");
    let installer = bench.www().join(INSTALLER);
    fs::create_dir_all(installer.parent().expect("a directory")).expect("www directories");
    fs::copy(built("stand-in-setup.exe"), &installer).expect("the installer is served");
    serve_fonts(bench);
}

/// A Bench that serves the pinned Runtime and the Stand-in's installer, with a ya-line root inside.
pub struct Fixture {
    pub bench: Bench,
    pub root: PathBuf,
    pub profile: Profile,
}

impl Fixture {
    /// A Fixture with nothing installed, for the tests of what installing does.
    pub fn new(kind: Kind) -> Self {
        Self::with_options(&Options::new(kind))
    }

    /// A Fixture with the Stand-in installed and its Environment ready, as `ya-line provision`
    /// reports it: a copy of the prepared Environment, made ready for this Bench
    /// ([`super::prepared`]), or, with `YA_LINE_TEST_FRESH`, one installed from nothing. For the
    /// tests that need the Stand-in installed and look at nothing a first install leaves. Wine
    /// cannot update its Prefix, whose programs and libraries are the template's.
    pub fn prepared(kind: Kind) -> Self {
        Self::prepared_with_options(&Options::new(kind))
    }

    /// [`Self::prepared`] whose Prefix has files of its own, for the tests that have it updated.
    pub fn prepared_for_updates(kind: Kind) -> Self {
        Self::prepared_with(&Options::new(kind), Files::Own)
    }

    /// [`Self::prepared`] on a Bench started with `options`. The template was made on a Bench of
    /// the same kind with the default options: what the options change, Provisioning puts right.
    pub fn prepared_with_options(options: &Options) -> Self {
        Self::prepared_with(options, Files::Shared)
    }

    fn prepared_with(options: &Options, files: Files) -> Self {
        let fixture = Self::with_options(options);
        if !super::prepared::fresh_forced() {
            super::prepared::restore(
                &super::prepared::store(),
                &fixture.bench,
                &fixture.root.join("data"),
                files,
            );
        }
        let run = fixture.succeed(&["provision"]);
        assert_eq!(
            get(run.first("provision"), "stamp"),
            "fresh",
            "{}",
            run.stdout
        );
        fixture
    }

    /// A Fixture with nothing installed, whose Runtime is ya-line's double of Wine, chosen as a user
    /// chooses a Wine at a path (`tests/assets/wine-double.rs`): for the tests of what
    /// ya-line does around Wine, whose Provisioning then takes a second or two and starts no Wine.
    /// No Managed runtime is linked into its root.
    pub fn on_double(kind: Kind) -> Self {
        let bench = Bench::start(&Options::new(kind)).expect("a Bench");
        known_fonts_alone(&bench);
        serve_assets(&bench);
        let root = bench.dir().join("ya-line-root");
        super::acknowledge_notice(&root);
        super::quiet_updates(&root);
        let fixture = Self {
            bench,
            root,
            profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
        };
        let double = super::wine_double::runtime();
        fixture.succeed(&["runtime", "use", double.to_str().expect("UTF-8")]);
        fixture
    }

    /// A Fixture on a Bench started with `options`.
    pub fn with_options(options: &Options) -> Self {
        let bench = Bench::start(options).expect("a Bench");
        known_fonts_alone(&bench);
        serve_assets(&bench);
        let root = bench.dir().join("ya-line-root");
        // The Managed runtimes of earlier runs, so that this test does not unpack one again.
        super::stand_in::runtimes_from_store(&bench, &root);
        super::acknowledge_notice(&root);
        super::quiet_updates(&root);
        Self {
            bench,
            root,
            profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
        }
    }

    /// A `ya-line` with `args` in the Bench, on this root.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command: Command = self.bench.command(super::ya_line_binary());
        command
            .args(args)
            .env("YA_LINE_ROOT", &self.root)
            .env(ya_line::runtime::OVERLAY_VAR, super::runtime_overlay());
        if let Some(dir) = std::env::var_os(WATCH_RECORDS_VAR) {
            let name = self.bench.dir().file_name().expect("the Bench's name");
            let file = PathBuf::from(dir).join(format!("{}.records", name.to_string_lossy()));
            command.env(ya_line::popups::RECORDS_VAR, file);
        }
        command
    }

    /// Runs a command to its end, which says by its status whether it failed, with a code.
    pub fn ya_line(&self, args: &[&str]) -> Run {
        let finished = finish(self.command(args), LONG);
        let run = Run::from(Output {
            status: finished.status,
            stdout: finished.stdout.into_bytes(),
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        run
    }

    /// Runs a command that must succeed.
    pub fn succeed(&self, args: &[&str]) -> Run {
        let run = self.ya_line(args);
        assert_eq!(run.status, 0, "ya-line {}:\n{}", args.join(" "), run.stdout);
        run
    }

    pub fn status(&self) -> Record {
        self.ya_line(&["status"]).first("status").clone()
    }

    /// Waits until `ya-line status` reports `key=value`.
    pub fn status_until(&self, key: &str, value: &str) -> Record {
        let deadline = Instant::now() + SOON;
        loop {
            let status = self.status();
            if get(&status, key) == value {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "ya-line status did not report {key}={value} within {SOON:?}; it reported {}",
                status.to_line()
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// Waits until `ya-line status` reports `key=value`, at most `limit`, and gives how long it
    /// took.
    pub fn status_within(&self, key: &str, value: &str, limit: Duration) -> Duration {
        let start = Instant::now();
        loop {
            let status = self.status();
            if get(&status, key) == value {
                let took = start.elapsed();
                assert!(
                    took < limit,
                    "ya-line status reported {key}={value} only after {took:?}, later than \
                     {limit:?}"
                );
                return took;
            }
            assert!(
                start.elapsed() < limit,
                "ya-line status did not report {key}={value} within {limit:?}; it reported {}",
                status.to_line()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn prefix(&self) -> PathBuf {
        self.root.join("data/environments/default/prefix")
    }

    /// Registers a program in the Prefix to start with Windows, as an application does to start on
    /// login, once nothing runs there that would write the registry over it. Gives the file on drive
    /// C: that the program leaves when Wine starts it.
    pub fn start_with_windows(&self) -> PathBuf {
        eventually("the Prefix's programs to end", || {
            ya_line::procs::of_prefix(&self.prefix())
                .is_empty()
                .then_some(())
        });
        let mut hive = fs::OpenOptions::new()
            .append(true)
            .open(self.prefix().join("user.reg"))
            .expect("user.reg");
        writeln!(
            hive,
            "\n[Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\Run] 1\n\
             \"with-windows\"=\"cmd.exe /c echo started > C:\\\\started-with-windows\""
        )
        .expect("the value is written");
        self.prefix().join("drive_c/started-with-windows")
    }

    pub fn members(&self) -> Vec<u32> {
        ya_line::procs::members(&self.prefix())
            .iter()
            .map(|p| p.pid)
            .collect()
    }

    /// With `YA_LINE_DESKTOP_SHOTS` naming a folder, saves what the screen shows there as
    /// `NAME.png`, for a person to look at: the Stand-in's windows, never LINE's. GNOME Shell takes
    /// a screenshot for a caller that owns one of a few names, `org.gnome.Screenshot` among them,
    /// which nothing else owns in a Bench; on an X server, the root window holds what shows.
    pub fn shot(&self, name: &str) {
        let Some(dir) = std::env::var_os("YA_LINE_DESKTOP_SHOTS") else {
            return;
        };
        let file = PathBuf::from(dir).join(format!("{name}.png"));
        if self.bench.kind() == Kind::Gnome {
            let script = r#"
import sys
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
              "RequestName", GLib.Variant("(su)", ("org.gnome.Screenshot", 4)), None,
              Gio.DBusCallFlags.NONE, -1, None)
bus.call_sync("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot",
              "org.gnome.Shell.Screenshot", "Screenshot",
              GLib.Variant("(bbs)", (False, False, sys.argv[1])), GLib.VariantType("(bs)"),
              Gio.DBusCallFlags.NONE, -1, None)
"#;
            let out = self
                .bench
                .command("python3")
                .args(["-c", script])
                .arg(&file)
                .output()
                .expect("python3 runs");
            assert!(out.status.success(), "a screenshot: {out:?}");
            return;
        }
        let root = {
            use x11rb::connection::Connection as _;
            let (conn, screen) = x11rb::connect(Some(self.bench.display())).expect("the display");
            conn.setup().roots[screen].root
        };
        let pixels = self.bench.pixels(root).expect("the screen's pixels");
        let out = fs::File::create(&file).expect("the screenshot's file");
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(out), pixels.width, pixels.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = pixels
            .rgb
            .iter()
            .flat_map(|(r, g, b)| [*r, *g, *b])
            .collect();
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&bytes))
            .expect("the screenshot is written");
    }

    /// The session log as it is now.
    pub fn log(&self) -> String {
        fs::read_to_string(self.root.join("state/logs/default/session.log")).unwrap_or_default()
    }

    /// The Supervisor's pid, as the session log notes it.
    pub fn supervisor_pid(&self) -> u32 {
        self.log()
            .lines()
            .filter(|line| line.contains("event=supervisor"))
            .filter_map(|line| {
                line.split_whitespace()
                    .find_map(|field| field.strip_prefix("pid="))
                    .and_then(|pid| pid.parse().ok())
            })
            .next_back()
            .expect("the session log names the Supervisor")
    }

    /// Has the Stand-in's next starts be as `setting` says (`login-first`, `frameless`), by the
    /// file that its control command `SETTING on` writes, which takes a Session to ask it in
    /// (`docs/stand-in.md`).
    pub fn next_start(&self, setting: &str) {
        let user = self
            .prefix()
            .join("drive_c/users")
            .join(ya_line::environment::WINDOWS_USER);
        fs::write(user.join("AppData/Local/YaLineStandIn").join(setting), "")
            .expect("the Stand-in's folder");
    }

    /// Asks the Stand-in one command on a connection of its own; it must succeed.
    pub fn ask(&self, command: &str) -> Value {
        let answer = self.try_ask(command);
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// Asks the Stand-in one command on a connection of its own and gives its answer, which may
    /// say it failed.
    pub fn try_ask(&self, command: &str) -> Value {
        // The port file is read again at each try: a Stand-in that ended left the one it wrote,
        // which names a port nobody listens on until the next Stand-in writes its own.
        let stream = eventually("the control interface to answer", || {
            let users = self.prefix().join("drive_c/users");
            let port_file = fs::read_dir(users)
                .ok()?
                .filter_map(Result::ok)
                .map(|u| u.path().join("AppData/Local/YaLineStandIn/control.port"))
                .find(|p| p.is_file())?;
            let port: u16 = fs::read_to_string(port_file).ok()?.trim().parse().ok()?;
            TcpStream::connect(("127.0.0.1", port)).ok()
        });
        stream.set_read_timeout(Some(SOON)).expect("a timeout");
        let mut writer = stream.try_clone().expect("a second handle");
        writeln!(writer, "{command}").expect("sent");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("an answer");
        let answer: Value = serde_json::from_str(&line).expect("JSON");
        answer
    }

    /// Whether the Stand-in's main window is `shown` or `hidden`.
    pub fn main(&self) -> String {
        self.ask("state")["main"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// Waits until the Stand-in's main window is `state`, and `ya-line status` agrees.
    pub fn main_until(&self, state: &str) {
        eventually(&format!("the main window to be {state}"), || {
            (self.main() == state).then_some(())
        });
        self.status_until("windows.main", if state == "shown" { "1" } else { "0" });
    }
}
