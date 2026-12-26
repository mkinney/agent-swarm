//! The stop of `coor wrap --headless` (NeoTech/agent-swarm#678): SIGTERM ends the tool and all its child processes. On Unix the process table of the POSIX `ps` utility gives the tree and kill() of POSIX.1-2017 ends it; on Windows coor and each process below it are in one Job Object (`agent::signals`).

use std::time::Duration;

use portable_pty::{Child, ExitStatus};

use crate::agent::signals;
use crate::error::CoorError;

/// The time that the tool gets to end after SIGTERM. launchd sends SIGKILL to
/// coor after 20 s, systemd after 90 s.
const GRACE: Duration = Duration::from_secs(10);

/// Asks the wrapper loop to end the tool.
pub type Asked = fn() -> bool;

/// Catch the stop signals. Call it just before the start of the tool: before
/// that, a signal ends coor at once.
pub fn install() -> Result<Asked, CoorError> {
    #[cfg(windows)]
    signals::tie_own_children().map_err(|err| {
        CoorError::Io(format!(
            "cannot make the job of the headless session: {err}"
        ))
    })?;
    signals::install();
    Ok(signals::requested)
}

/// End the tool and its child processes. A stop that was asked for is a good
/// end: the exit code is 0, so a service manager sees no failure.
pub fn end(child: &mut dyn Child, note: &mut dyn FnMut(&str)) -> ExitStatus {
    note(&format!(
        "coor wrap: {}: the program and its child processes end",
        signals::name()
    ));
    imp::end_tree(child, GRACE);
    ExitStatus::with_exit_code(0)
}

#[cfg(unix)]
mod imp {
    use std::collections::BTreeMap;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use portable_pty::Child;

    /// One row of the process table.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct Row {
        pub pid: i32,
        pub parent: i32,
        pub group: i32,
    }

    /// Read the lines `pid ppid pgid stat`. A zombie has ended already.
    pub(super) fn rows(text: &str) -> Vec<Row> {
        text.lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let mut number = || words.next()?.parse::<i32>().ok();
                let (pid, parent, group) = (number()?, number()?, number()?);
                let ended = words.next().is_some_and(|stat| stat.starts_with('Z'));
                (!ended && pid > 1).then_some(Row { pid, parent, group })
            })
            .collect()
    }

    fn table() -> Vec<Row> {
        Command::new("ps")
            .args([
                "-A", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "stat=",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|out| rows(&String::from_utf8_lossy(&out.stdout)))
            .unwrap_or_default()
    }

    /// The processes of the tool, each with its group. A process that loses
    /// its parent stays in the list: the list keeps what an earlier look found.
    #[derive(Debug, Default)]
    pub(super) struct Tree(pub BTreeMap<i32, i32>);

    impl Tree {
        /// Drop what ended (a different process with the same id has a
        /// different group), then add each child, and each member of a group
        /// that a process of the tree leads.
        pub(super) fn look(&mut self, root: i32, rows: &[Row]) {
            self.0
                .retain(|pid, group| rows.iter().any(|r| r.pid == *pid && r.group == *group));
            loop {
                let before = self.0.len();
                for row in rows {
                    let known = |id: i32| id == root || self.0.contains_key(&id);
                    if row.pid == root || known(row.parent) || known(row.group) {
                        self.0.insert(row.pid, row.group);
                    }
                }
                if self.0.len() == before {
                    break;
                }
            }
        }
    }

    fn signal(pid: i32, signum: libc::c_int) {
        // SAFETY: kill() has no pointer. A process that ended gives an error.
        unsafe {
            libc::kill(pid, signum);
        }
    }

    pub(super) fn end_tree(child: &mut dyn Child, grace: Duration) {
        let root = child.process_id().and_then(|id| i32::try_from(id).ok());
        let Some(root) = root.filter(|root| *root > 1) else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        let mut tree = Tree::default();
        tree.look(root, &table());
        // The tool leads a session, so also a group. This also reaches it
        // when `ps` is missing.
        signal(-root, libc::SIGTERM);
        for (pid, group) in &tree.0 {
            if *group != root {
                signal(*pid, libc::SIGTERM);
            }
        }
        let until = Instant::now() + grace;
        let mut ended = false;
        loop {
            ended = ended || matches!(child.try_wait(), Ok(Some(_)));
            tree.look(root, &table());
            if (ended && tree.0.is_empty()) || Instant::now() >= until {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        for pid in tree.0.keys() {
            signal(*pid, libc::SIGKILL);
        }
        if !ended {
            signal(-root, libc::SIGKILL);
            let _ = child.wait();
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use portable_pty::Child;

    /// The tool ends at once: Windows has no signal that each program reads.
    /// Its child processes end with coor, which holds their job.
    pub(super) fn end_tree(child: &mut dyn Child, _grace: Duration) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(all(test, unix))]
#[path = "stop_tests.rs"]
mod tests;
