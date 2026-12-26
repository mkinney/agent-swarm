//! The terminal of `coor wrap --headless` (NeoTech/agent-swarm#678): a screen that only coor holds, its answers to the questions of the tool, and the file with the last screen; uses the vt100 crate, and the answers are from the public xterm "Control Sequences" document (DSR and DA).

use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use super::feed::Log;
use super::log_file;
use super::pty::Terminal;
use super::write::lock;

/// The fixed window size, as (columns, rows). In 80 columns a typed line wraps
/// and the check before Enter can fail (docs/wrap.md, "Codex").
pub const SIZE: (u16, u16) = (200, 50);

/// The `TERM` of the tool: a service manager gives none, and the screen model
/// reads the sequences of xterm.
pub const TERM: (&str, &str) = ("TERM", "xterm-256color");

/// The name of the file with the last screen, in the folder of the log.
pub const SCREEN_FILE: &str = "screen.txt";

/// The shortest time between two writes of the screen file.
const SAVE_EACH: Duration = Duration::from_secs(1);

/// Collects the answers of a terminal. Without the answer to `ESC [ 6 n`, the
/// pseudo-terminal of Windows shows nothing of the tool.
#[derive(Default)]
struct Answers(Vec<u8>);

impl vt100::Callbacks for Answers {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|p| p.first()).copied();
        match (i1, first.unwrap_or(0), c) {
            (None, 5, 'n') => self.0.extend_from_slice(b"\x1b[0n"),
            (None, 6, 'n') => {
                let (rows, cols) = screen.size();
                let (row, col) = screen.cursor_position();
                let (row, col) = ((row + 1).min(rows), (col + 1).min(cols));
                self.0
                    .extend_from_slice(format!("\x1b[{row};{col}R").as_bytes());
            }
            // A VT100 with the advanced video option.
            (None, 0, 'c') => self.0.extend_from_slice(b"\x1b[?1;2c"),
            _ => {}
        }
    }
}

/// The screen that no user sees.
struct Screen {
    parser: vt100::Parser<Answers>,
    changed: bool,
}

fn parser() -> vt100::Parser<Answers> {
    vt100::Parser::new_with_callbacks(SIZE.1, SIZE.0, 0, Answers::default())
}

impl Screen {
    fn new() -> Screen {
        Screen {
            parser: parser(),
            changed: true,
        }
    }

    /// Take the output of the tool. Returns the answers to its questions.
    fn process(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.changed = true;
        let parser = &mut self.parser;
        if catch_unwind(AssertUnwindSafe(|| parser.process(bytes))).is_err() {
            // The tool goes on: the file shows what it draws from now on.
            self.parser = self::parser();
        }
        std::mem::take(&mut self.parser.callbacks_mut().0)
    }

    /// The rows with no spaces at their ends and no empty rows at the end.
    fn text(&self) -> String {
        let rows = self.parser.screen().rows(0, SIZE.0);
        let rows: Vec<String> = rows.map(|row| row.trim_end().to_string()).collect();
        format!("{}\n", rows.join("\n").trim_end())
    }
}

/// The output of the tool goes to the hidden screen.
struct Output {
    screen: Arc<Mutex<Screen>>,
    answers: Sender<Vec<u8>>,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let answers = lock(&self.screen).process(bytes);
        if !answers.is_empty() {
            // The reader ends only with the tool.
            let _ = self.answers.send(answers);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The input of the tool: only the answers of the terminal, never a key.
struct Input {
    answers: Receiver<Vec<u8>>,
    rest: Vec<u8>,
}

impl Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.rest.is_empty() {
            match self.answers.recv() {
                Ok(answers) => self.rest = answers,
                Err(_) => return Ok(0),
            }
        }
        let n = self.rest.len().min(buf.len());
        buf[..n].copy_from_slice(&self.rest[..n]);
        self.rest.drain(..n);
        Ok(n)
    }
}

/// The thread that keeps the screen file. [`Saver::finish`] writes the last
/// screen.
pub struct Saver {
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

impl Saver {
    /// Write the last screen and end the thread.
    pub fn finish(self) {
        drop(self.stop);
        let _ = self.thread.join();
    }
}

/// Write the file as a new private file, then move it to its name: a reader
/// never sees a part of a screen. A file that a stopped coor left goes first:
/// on Windows, `set_len` on the append handle is refused.
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("new");
    match std::fs::remove_file(&new) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    let mut file = log_file::open_private(&new)?;
    file.write_all(text.as_bytes())?;
    drop(file);
    std::fs::rename(&new, path)
}

/// The terminal for a tool that no user sees, and the writer of `file`.
pub fn terminal(file: PathBuf, log: Log) -> (Terminal, Saver) {
    let screen = Arc::new(Mutex::new(Screen::new()));
    let (answers_tx, answers_rx) = mpsc::channel();
    let terminal = Terminal {
        input: Box::new(Input {
            answers: answers_rx,
            rest: Vec::new(),
        }),
        output: Box::new(Output {
            screen: Arc::clone(&screen),
            answers: answers_tx,
        }),
        size: Box::new(|| Some(SIZE)),
    };
    let (stop, stopped) = mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let mut failed = false;
        loop {
            let text = {
                let mut screen = lock(&screen);
                std::mem::take(&mut screen.changed).then(|| screen.text())
            };
            if let Some(Err(err)) = text.map(|text| save(&file, &text)) {
                lock(&screen).changed = true;
                if !std::mem::replace(&mut failed, true) {
                    let _ = log.line(&format!(
                        "coor wrap: cannot write the screen file {}: {err}",
                        file.display()
                    ));
                }
            }
            match stopped.recv_timeout(SAVE_EACH) {
                Err(RecvTimeoutError::Timeout) => {}
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        // The output after the last write.
        let text = lock(&screen).text();
        let _ = save(&file, &text);
    });
    (terminal, Saver { stop, thread })
}

/// The log lines of a headless start: where the screen is, and what a person
/// must do one time by hand (#678). No one can answer a dialog later.
pub fn start_lines(tool: &str, file: &Path) -> [String; 2] {
    let (cols, rows) = SIZE;
    let folder = std::env::current_dir().map_or_else(
        |_| "the work folder".to_string(),
        |dir| dir.display().to_string(),
    );
    [
        format!(
            "coor wrap: headless: a terminal of {cols}x{rows} that only coor holds · the last \
             screen is in {} (it can hold secrets)",
            file.display()
        ),
        format!(
            "coor wrap: headless: a person must do this one time by hand, as this user: start \
             {tool} in a normal terminal in the folder {folder}, log in, and accept the \
             question about the trust of the folder. While a dialog shows, coor types nothing"
        ),
    ]
}

#[cfg(test)]
#[path = "headless_tests.rs"]
mod tests;
