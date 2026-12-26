//! The times of the `coor monitor` loop (docs/protocol.md, sections 5 and 8); moved out of monitor.rs for the 400-line rule (NeoTech/agent-swarm#688).

use std::time::Duration;

/// The times of the monitor loop. Tests use short values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timings {
    /// The time between heartbeats (docs/protocol.md: 5 minutes).
    pub heartbeat: Duration,
    /// The first wait before a reconnect.
    pub backoff_min: Duration,
    /// The longest wait before a reconnect.
    pub backoff_max: Duration,
    /// The limit of the TCP connection and of the stream handshake.
    pub connect: Duration,
}

impl Default for Timings {
    fn default() -> Timings {
        Timings {
            heartbeat: Duration::from_secs(300),
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            connect: Duration::from_secs(15),
        }
    }
}
