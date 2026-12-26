//! End-to-end tests of `coor wrap --headless` (NeoTech/agent-swarm#678) on Linux, macOS and Windows: a stand-in `claude`, built with `rustc`, in the terminal that only coor holds, against the local test broker. No network.
// Integration tests: AGENTS.md permits unwrap, expect and panic in tests.
#![cfg(feature = "wrap")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use common::run::{coor, coor_command, finish};
use common::tied::Started;
use common::{unique, Broker};

/// The stand-in tool. It draws an input field, keeps each line that it reads
/// in `got`, and starts a child of its own. The child writes to `beat` while
/// it lives; on Unix it leads its own process group, as a background job of a
/// shell does.
const TOOL: &str = r#"
use std::{env, fs, io::Write, process::Command, thread::sleep, time::Duration};
fn main() {
    let dir = std::path::PathBuf::from(env::var("COOR_678_DIR").unwrap());
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("beat") {
        for n in 0..3000 {
            fs::write(dir.join("beat"), n.to_string()).unwrap();
            sleep(Duration::from_millis(50));
        }
        return;
    }
    fs::write(dir.join("args"), args.join("\n")).unwrap();
    fs::write(dir.join("term"), env::var("TERM").unwrap_or_default()).unwrap();
    let mut child = Command::new(env::current_exe().unwrap());
    child.arg("beat");
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut child, 0);
    child.spawn().unwrap();
    let frame = "─".repeat(30);
    let mut out = std::io::stdout();
    loop {
        write!(out, "\x1b[2J\x1b[Hstand-in tool\r\n{frame}\r\n❯ \r\n{frame}\x1b[3;3H").unwrap();
        out.flush().unwrap();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).unwrap() == 0 {
            return;
        }
        let mut got = fs::read_to_string(dir.join("got")).unwrap_or_default();
        got.push_str(&line);
        fs::write(dir.join("got"), got).unwrap();
        if line.trim_end().ends_with("quit") {
            std::process::exit(7);
        }
    }
}
"#;

/// The tool, built one time for this test process.
fn tool() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tool-{}", unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("tool.rs");
        let exe = dir.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&source, TOOL).unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let built = Command::new(rustc)
            .args(["--edition", "2021", "-o"])
            .args([&exe, &source])
            .status()
            .unwrap();
        assert!(built.success(), "the stand-in tool does not build");
        exe
    })
}

struct Session {
    broker: Broker,
    home: PathBuf,
    dir: PathBuf,
    wrap: Option<Started>,
}

impl Session {
    /// Start `coor wrap --headless <flags> -- claude` with no terminal, and
    /// wait until the tool shows its field.
    fn start(agent: &str, flags: &[&str]) -> Session {
        let broker = Broker::start();
        let live = &broker.state.live_ts;
        live.store(true, std::sync::atomic::Ordering::SeqCst);
        let home = broker.home(agent);
        let dir = home.join("tool");
        std::fs::create_dir(&dir).unwrap();
        let mut config = std::fs::OpenOptions::new()
            .append(true)
            .open(home.join("config.toml"))
            .unwrap();
        writeln!(
            config,
            "\n[wrap]\npreflight = false\ndirect_from = [\"boss\"]"
        )
        .unwrap();
        let words = [&["wrap", "--headless"], flags, &["--"]].concat();
        let wrap = coor_command(&home, &words)
            .arg(tool())
            .env("COOR_678_DIR", &dir)
            .env_remove("TERM")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let session = Session {
            broker,
            home,
            dir,
            wrap: Some(wrap.into()),
        };
        session.wait("the field of the tool", |s| s.screen().contains('❯'));
        session.wait("the child of the tool", |s| !s.read("beat").is_empty());
        session
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.home.join("wrap").join("monitor.log")).unwrap_or_default()
    }

    fn screen(&self) -> String {
        std::fs::read_to_string(self.home.join("wrap").join("screen.txt")).unwrap_or_default()
    }

    fn wait(&self, what: &str, done: impl Fn(&Session) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "timeout: {what}\nlog:\n{}\nscreen:\n{}\ngot:\n{}",
                self.log(),
                self.screen(),
                self.read("got")
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The exit code of coor.
    fn end(&mut self) -> Option<i32> {
        finish(self.wrap.take().unwrap()).code
    }

    /// The child of the tool wrote its last beat.
    fn assert_child_ended(&self) {
        self.wait("the end of the child of the tool", |s| {
            let beat = s.read("beat");
            std::thread::sleep(Duration::from_millis(500));
            beat == s.read("beat")
        });
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.wrap.take());
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

#[test]
fn a_direct_message_reaches_the_tool_and_the_log_names_the_steps() {
    let mut session = Session::start("w678a", &[]);
    let args = session.read("args");
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(
        args[..3],
        ["--remote-control", "w678a", "--disallowedTools"]
    );
    assert_eq!(session.read("term"), "xterm-256color");
    let log = session.log();
    for part in [
        "remote control: on with --remote-control w678a",
        "headless: a terminal of 200x50",
        "log in, and accept the question about the trust",
    ] {
        assert!(log.contains(part), "{part}\n{log}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = session.home.join("wrap").join("screen.txt");
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    session.broker.push("boss", "w678a", "DIRECT first task");
    session.wait("the direct message", |s| {
        s.read("got").contains("first task")
    });
    let got = session.read("got");
    assert!(got.starts_with("[coor direct · from boss · seq "), "{got}");
    // The exit code of the tool is the one of coor, as in a normal wrap.
    session.broker.push("boss", "w678a", "DIRECT quit");
    assert_eq!(session.end(), Some(7), "{}", session.log());
}

/// The stop of each system: SIGTERM, and on Windows the end of the task, which
/// ends only the process of coor.
#[test]
fn a_stop_ends_the_tool_and_its_child() {
    let mut session = Session::start("w678b", &["--no-remote-control"]);
    assert!(!session.read("args").contains("--remote-control"));
    assert!(session.log().contains("remote control: off"));
    #[cfg(unix)]
    {
        common::agent_run::term(session.wrap.as_ref().unwrap());
        assert_eq!(session.end(), Some(0), "{}", session.log());
        let log = session.log();
        assert!(log.contains("SIGTERM: the program and its child"), "{log}");
        assert!(session.screen().contains("stand-in tool"));
    }
    #[cfg(windows)]
    {
        session.wrap.as_mut().unwrap().kill().unwrap();
        session.end();
    }
    session.assert_child_ended();
}

#[test]
fn a_headless_start_refuses_the_channel_delivery() {
    let broker = Broker::start();
    let home = broker.home("w678c");
    let words = ["wrap", "--headless", "--deliver", "channel", "--", "claude"];
    let run = coor(&home, &words);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.stderr.contains("--deliver type"), "{}", run.stderr);
    assert!(broker.subscribes().is_empty());
    let _ = std::fs::remove_dir_all(&home);
}
