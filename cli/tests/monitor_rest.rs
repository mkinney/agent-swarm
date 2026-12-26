//! The rest signal of the monitor (NeoTech/agent-swarm#688) against the local mock broker: it shows work at the cursor write of each message, also of one for a different agent, and rest after it.
// Integration tests: AGENTS.md permits unwrap, expect and panic in tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Write;
use std::time::Duration;

use common::Broker;
use coor::monitor::{self, MonitorOptions, Rest};
use coor::settings::{self, Overrides};

const QUIET: Duration = Duration::from_secs(60);

/// An output that records the signal at each flush. The monitor flushes it
/// directly before each cursor write.
struct Seen {
    rest: Rest,
    left: Vec<Duration>,
}

impl Write for Seen {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.left.push(self.rest.left(QUIET));
        Ok(())
    }
}

#[test]
fn the_monitor_works_until_the_cursor_write_and_then_it_is_at_rest() {
    let broker = Broker::start();
    let home = broker.home("rest-agent");
    broker.push("a1", "other-agent", "not for this agent");
    broker.push("a1", "all", "one");
    let flags = Overrides {
        home: Some(home.to_string_lossy().into_owned()),
        ..Overrides::default()
    };
    let settings = settings::load(&flags, &|_| None).unwrap();
    let token = coor::credentials::load(&settings.home).unwrap();
    let rest = Rest::default();
    let options = MonitorOptions {
        limit: Some(1),
        from: Some(0),
        rest: Some(rest.clone()),
        ..MonitorOptions::default()
    };
    let mut out = Seen {
        rest: rest.clone(),
        left: Vec::new(),
    };
    let mut diag = Vec::new();
    monitor::run(&settings, &token, &options, &mut out, &mut diag).unwrap();
    // One flush for the message of the other agent, two for the printed one.
    assert_eq!(out.left, [QUIET; 3], "the monitor works at each flush");
    std::thread::sleep(Duration::from_millis(20));
    assert!(rest.left(QUIET) < QUIET, "the work ended with the monitor");
    assert_eq!(rest.left(Duration::from_millis(10)), Duration::ZERO);
}
