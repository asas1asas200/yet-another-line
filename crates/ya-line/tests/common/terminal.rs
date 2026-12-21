//! A native Wayland terminal in a sway Bench, which a test types into as a user does, on sway's own
//! seat, and what of it came through: the keys go to the window sway gives the keyboard, whatever
//! has it.

use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bench::Bench;
use serde_json::Value;

use super::stand_in::eventually;

/// The terminal's `app_id`.
const APP: &str = "typing";

/// A terminal that keeps the lines typed into it. It goes when it is dropped.
pub struct Terminal {
    child: Child,
    /// The file it keeps them in.
    kept: PathBuf,
    /// How many lines came through before the one [`Self::line`] gives.
    before: usize,
}

impl Terminal {
    /// Opens one on the workspace that has the focus, and types into it until a line comes through:
    /// a terminal that has the focus in sway's tree may not have the keyboard yet.
    pub fn open(bench: &Bench) -> Self {
        let kept = bench.dir().join("typed.txt");
        let child = bench
            .command("foot")
            .args([
                "--app-id",
                APP,
                "sh",
                "-c",
                &format!("cat > '{}'", kept.display()),
            ])
            .stderr(Stdio::null())
            .spawn()
            .expect("foot starts");
        let mut terminal = Self {
            child,
            kept,
            before: 0,
        };
        eventually("the terminal to have the focus", || {
            (focused_app(bench).as_deref() == Some(APP)).then_some(())
        });
        terminal.hears(bench);
        terminal
    }

    /// Types lines until one comes through whole: the terminal has the keyboard by then.
    pub fn hears(&mut self, bench: &Bench) {
        const LINE: &str = "warm";
        let mut typed = 0;
        eventually("a line typed into the terminal to come through", || {
            type_line(bench, LINE, 40).join().expect("the typing");
            typed += 1;
            self.read(self.before + typed, Duration::from_secs(3));
            let heard = self.lines().split_off(self.before);
            heard.iter().any(|line| line == LINE).then_some(())
        });
        // One typed again as the first was only slow may still come.
        self.read(self.before + typed, Duration::from_secs(2));
        self.before = self.lines().len();
    }

    /// The line typed into it since it last heard one, as much of it as came through, once its
    /// Return did, for which it has five seconds: empty without one.
    pub fn line(&self) -> String {
        self.read(self.before + 1, Duration::from_secs(5));
        self.lines()
            .into_iter()
            .nth(self.before)
            .unwrap_or_default()
    }

    /// The lines that came through whole.
    fn lines(&self) -> Vec<String> {
        let read = std::fs::read_to_string(&self.kept).unwrap_or_default();
        read.split_inclusive('\n')
            .filter(|line| line.ends_with('\n'))
            .map(|line| line.trim_end().to_owned())
            .collect()
    }

    /// Whether as many lines as `count` come through within `limit`.
    fn read(&self, count: usize, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while self.lines().len() < count && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.lines().len() >= count
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Types `text` and Return on sway's seat, `delay` milliseconds between keys, while the test goes
/// on. Each run of wtype is a new virtual keyboard, and sway now and then loses the first key one
/// sends: a Shift first, which types nothing, and a pause.
pub fn type_line(bench: &Bench, text: &str, delay: u32) -> JoinHandle<()> {
    let mut typer = bench.command("wtype");
    typer.args(["-k", "Shift_L", "-s", "200", "-d", &delay.to_string()]);
    typer.args([text, "-k", "Return"]);
    std::thread::spawn(move || {
        let typed = typer.output().expect("wtype runs");
        assert!(typed.status.success(), "{typed:?}");
    })
}

/// The `app_id` of the native Wayland window that has the focus in sway's tree.
fn focused_app(bench: &Bench) -> Option<String> {
    fn find(node: &Value) -> Option<String> {
        if node["focused"] == true {
            return node["app_id"].as_str().map(str::to_owned);
        }
        ["nodes", "floating_nodes"]
            .iter()
            .filter_map(|kind| node[*kind].as_array())
            .flatten()
            .find_map(find)
    }
    let tree = bench
        .msg(&["-r", "-t", "get_tree"])
        .expect("sway's message tool runs");
    find(&serde_json::from_slice(&tree.stdout).expect("sway's tree"))
}
