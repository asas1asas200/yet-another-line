//! Just enough WebDriver to drive the real Launcher window: `tauri-driver` started inside a Bench
//! proxies to `WebKitWebDriver`, which opens the window on the Bench's display.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Bench;
use crate::error::{Error, Result, err};

/// How often a driver that ended before it was ready is started, each time on other ports.
const ATTEMPTS: usize = 3;
/// How long the driver may take to become ready.
const READY_TIMEOUT: Duration = Duration::from_secs(30);
/// How long one request may wait for an answer; opening a window waits for its page to load.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(90);
/// The key under which WebDriver passes an element (W3C WebDriver, "web element identifier").
const ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

/// A `tauri-driver` running inside a Bench.
#[derive(Debug)]
pub struct Driver {
    child: Child,
    client: Client,
}

impl Driver {
    /// Starts `tauri-driver` in the Bench with extra environment for the window it will open, and
    /// waits until it reports itself ready. Its two ports are free when they are chosen, but another
    /// program can take one before the driver binds it, and the driver then ends at once: it is
    /// started again on other ports, as the Bench starts its VNC server again.
    pub fn start(bench: &Bench, env: &[(&str, &std::ffi::OsStr)]) -> Result<Self> {
        let mut last = String::new();
        for _ in 0..ATTEMPTS {
            match Self::start_once(bench, env)? {
                Ok(driver) => return Ok(driver),
                Err(ended) => last = ended,
            }
        }
        err(last)
    }

    /// One try of [`Self::start`]; the inner error says why a driver that ended did.
    fn start_once(
        bench: &Bench,
        env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<std::result::Result<Self, String>> {
        let port = free_port()?;
        let native = free_port()?;
        // What it says goes to the Bench's directory, so that a driver that ends at once can say
        // why.
        let said = bench.dir().join(format!("tauri-driver-{port}.log"));
        let log = fs::File::create(&said)?;
        let mut cmd = bench.command(tauri_driver());
        cmd.args([
            "--port",
            &port.to_string(),
            "--native-port",
            &native.to_string(),
        ])
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));
        for (name, value) in env {
            cmd.env(name, value);
        }
        let child = cmd
            .spawn()
            .map_err(|e| Error(format!("cannot start tauri-driver: {e}")))?;
        // From here on, dropping the driver stops the process, whatever happens below.
        let mut driver = Self {
            child,
            client: Client::new(format!("http://127.0.0.1:{port}")),
        };
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            if let Ok(Some(status)) = driver.child.try_wait() {
                let text = fs::read_to_string(&said).unwrap_or_default();
                let lines: Vec<&str> = text.lines().collect();
                let last = lines[lines.len().saturating_sub(10)..].join("\n");
                return Ok(Err(format!(
                    "tauri-driver ended ({status}), saying:\n{last}"
                )));
            }
            let ready = driver
                .client
                .call("GET", "/status", None)
                .is_ok_and(|v| v["ready"] == Value::Bool(true));
            if ready {
                return Ok(Ok(driver));
            }
            if Instant::now() > deadline {
                return err("tauri-driver did not become ready");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Opens the application at `binary` in a new WebDriver session: one window.
    pub fn open(&self, binary: &Path) -> Result<Window> {
        let caps = json!({
            "capabilities": {
                "alwaysMatch": {
                    "browserName": "wry",
                    "tauri:options": { "application": binary },
                }
            }
        });
        let value = self.client.call("POST", "/session", Some(caps))?;
        let id = value["sessionId"]
            .as_str()
            .ok_or_else(|| Error(format!("no session id in {value}")))?
            .to_owned();
        Ok(Window {
            client: self.client.clone(),
            id,
        })
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

/// `tauri-driver`: the one `cargo install` put in Cargo's home, else the one on the search path.
fn tauri_driver() -> PathBuf {
    let installed = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cargo")))
        .map(|home| home.join("bin/tauri-driver"));
    match installed {
        Some(path) if path.is_file() => path,
        _ => "tauri-driver".into(),
    }
}

/// Plain WebDriver requests to the driver on the loopback interface.
#[derive(Debug, Clone)]
struct Client {
    agent: ureq::Agent,
    base: String,
}

impl Client {
    fn new(base: String) -> Self {
        let agent = ureq::AgentBuilder::new()
            // Never through a proxy, whatever the environment or another crate's features say.
            .try_proxy_from_env(false)
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(ANSWER_TIMEOUT)
            .build();
        Self { agent, base }
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let request = self.agent.request(method, &format!("{}{path}", self.base));
        let response = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        let value: Value = match response {
            Ok(r) => r.into_json()?,
            Err(ureq::Error::Status(_, r)) => r.into_json()?,
            Err(e) => return err(format!("WebDriver {method} {path}: {e}")),
        };
        let value = value["value"].clone();
        if let Some(error) = value.get("error").and_then(Value::as_str) {
            return err(format!(
                "WebDriver {method} {path}: {error}: {}",
                value["message"].as_str().unwrap_or_default()
            ));
        }
        Ok(value)
    }
}

/// One open window of the application, driven through its WebDriver session.
#[derive(Debug)]
pub struct Window {
    client: Client,
    id: String,
}

/// An element found in the window.
#[derive(Debug, Clone)]
pub struct Element(String);

impl Window {
    fn path(&self, rest: &str) -> String {
        format!("/session/{}{rest}", self.id)
    }

    /// The first element that matches a CSS selector now, if any.
    pub fn find(&self, css: &str) -> Option<Element> {
        let value = self
            .client
            .call(
                "POST",
                &self.path("/element"),
                Some(json!({ "using": "css selector", "value": css })),
            )
            .ok()?;
        value
            .as_object()
            .and_then(|o| o.values().next())
            .and_then(Value::as_str)
            .map(|id| Element(id.to_owned()))
    }

    /// The element a script returns, if it returns one: for an element no CSS selector can name,
    /// such as the list item with a given text.
    pub fn find_by_script(&self, script: &str) -> Option<Element> {
        let value = self.execute(script).ok()?;
        value
            .get(ELEMENT_KEY)
            .and_then(Value::as_str)
            .map(|id| Element(id.to_owned()))
    }

    /// Waits until an element matches.
    pub fn wait_for(&self, css: &str, timeout: Duration) -> Result<Element> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(element) = self.find(css) {
                return Ok(element);
            }
            if Instant::now() > deadline {
                return err(format!("no element matches {css}"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// An element's visible text.
    pub fn text(&self, element: &Element) -> Result<String> {
        let value = self.client.call(
            "GET",
            &self.path(&format!("/element/{}/text", element.0)),
            None,
        )?;
        Ok(value.as_str().unwrap_or_default().to_owned())
    }

    /// One attribute of an element.
    pub fn attribute(&self, element: &Element, name: &str) -> Result<Option<String>> {
        let value = self.client.call(
            "GET",
            &self.path(&format!("/element/{}/attribute/{name}", element.0)),
            None,
        )?;
        Ok(value.as_str().map(str::to_owned))
    }

    /// Clicks an element: the page receives a click at the element's centre.
    pub fn click(&self, element: &Element) -> Result<()> {
        self.client
            .call(
                "POST",
                &self.path(&format!("/element/{}/click", element.0)),
                Some(json!({})),
            )
            .map(|_| ())
    }

    /// Runs a script in the page as the body of a function and returns what it returns.
    pub fn execute(&self, script: &str) -> Result<Value> {
        self.client.call(
            "POST",
            &self.path("/execute/sync"),
            Some(json!({ "script": script, "args": [] })),
        )
    }

    /// A PNG of the window.
    pub fn screenshot(&self) -> Result<Vec<u8>> {
        use base64::Engine as _;
        let value = self.client.call("GET", &self.path("/screenshot"), None)?;
        base64::engine::general_purpose::STANDARD
            .decode(value.as_str().unwrap_or_default())
            .map_err(|e| Error(e.to_string()))
    }

    /// The page's markup, for a failure report.
    pub fn source(&self) -> Result<String> {
        let value = self.client.call("GET", &self.path("/source"), None)?;
        Ok(value.as_str().unwrap_or_default().to_owned())
    }

    /// Closes the window and ends its WebDriver session.
    pub fn close(self) -> Result<()> {
        self.client.call("DELETE", &self.path(""), None).map(|_| ())
    }
}
