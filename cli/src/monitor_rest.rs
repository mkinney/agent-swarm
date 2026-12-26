//! The rest signal of the monitor (NeoTech/agent-swarm#688): it tells the `coor agent run` loop if the monitor still works on a frame (the cursor write, a gap, a poll answer) or waits for the next one; the need is from decision 561.2.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct State {
    working: bool,
    /// The end of the last work. `None` before the first frame.
    since: Option<Instant>,
}

/// A shared signal: each clone shows the same monitor.
#[derive(Debug, Clone, Default)]
pub struct Rest(Arc<Mutex<State>>);

/// Two signals are equal when they show the same monitor.
impl PartialEq for Rest {
    fn eq(&self, other: &Rest) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Rest {}

/// The monitor works until this value drops, also when the work fails.
#[derive(Debug)]
pub struct Working(Rest);

impl Rest {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The monitor starts to work on what it received.
    pub fn working(&self) -> Working {
        self.state().working = true;
        Working(self.clone())
    }

    /// The time that is left until the monitor was at rest for `quiet`. Zero
    /// means: it waited that long for a frame, and none came. A monitor that
    /// works has the whole time left.
    pub fn left(&self, quiet: Duration) -> Duration {
        let state = self.state();
        if state.working {
            return quiet;
        }
        state
            .since
            .map_or(Duration::ZERO, |t| quiet.saturating_sub(t.elapsed()))
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.working = false;
        state.since = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_monitor_with_no_frame_yet_is_at_rest() {
        assert_eq!(Rest::default().left(LONG), Duration::ZERO);
    }

    #[test]
    fn the_quiet_time_starts_when_the_work_ends() {
        let rest = Rest::default();
        let work = rest.clone().working();
        assert_eq!(rest.left(LONG), LONG);
        drop(work);
        let left = rest.left(LONG);
        assert!(left > Duration::ZERO && left <= LONG, "{left:?}");
        assert_eq!(rest.left(Duration::ZERO), Duration::ZERO);
    }
}
