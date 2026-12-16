//! The processes and the time.
//!
//! The app implements [`ProcessSource`] and [`Clock`]. Tests use fakes, so a
//! test does not wait.

use std::time::Duration;

use super::config::RiotConfig;

/// One running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    /// The identifier of the process.
    pub pid: u32,
    /// The name of the executable file, for example `Riot Client.exe`.
    pub name: String,
}

/// The process list could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessError {
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

/// The source of the process list.
pub trait ProcessSource {
    /// Give the list of all running processes.
    fn list(&self) -> Result<Vec<ProcessInfo>, ProcessError>;
}

/// The time and the pause.
pub trait Clock {
    /// The time now, in seconds since the Unix epoch.
    fn now_unix(&self) -> u64;
    /// Wait for the given time.
    fn sleep(&self, duration: Duration);
}

/// Look for a name in a list of names. The comparison ignores the case.
pub fn name_in_list(name: &str, names: &[String]) -> bool {
    names.iter().any(|listed| listed.eq_ignore_ascii_case(name))
}

/// The processes whose names are in the list.
pub fn matching<'a>(processes: &'a [ProcessInfo], names: &[String]) -> Vec<&'a ProcessInfo> {
    processes
        .iter()
        .filter(|process| name_in_list(&process.name, names))
        .collect()
}

/// The game processes that run.
pub fn running_games<'a>(
    processes: &'a [ProcessInfo],
    config: &RiotConfig,
) -> Vec<&'a ProcessInfo> {
    matching(processes, &config.game_processes)
}

/// The LoL client processes that run.
pub fn running_lol_clients<'a>(
    processes: &'a [ProcessInfo],
    config: &RiotConfig,
) -> Vec<&'a ProcessInfo> {
    matching(processes, &config.lol_client_processes)
}

/// The client processes that run.
pub fn running_clients<'a>(
    processes: &'a [ProcessInfo],
    config: &RiotConfig,
) -> Vec<&'a ProcessInfo> {
    matching(processes, &config.client_processes)
}

/// The result of the wait for the exit of the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitResult {
    /// No client process runs.
    Exited,
    /// A client process still runs after the wait time.
    StillRuns,
}

/// Wait until no client process runs, or until the wait time ends.
///
/// The function looks at the list, then waits one interval and looks again.
/// It counts the looks from the wait time and the interval. It uses no
/// clock that runs by itself, so a fake clock can test it.
pub fn wait_for_exit(
    processes: &dyn ProcessSource,
    clock: &dyn Clock,
    config: &RiotConfig,
) -> Result<WaitResult, ProcessError> {
    wait_for_exit_within(processes, clock, config, config.exit_wait)
}

/// The same wait as [`wait_for_exit`], with a wait time that the caller gives.
pub fn wait_for_exit_within(
    processes: &dyn ProcessSource,
    clock: &dyn Clock,
    config: &RiotConfig,
    wait: Duration,
) -> Result<WaitResult, ProcessError> {
    let interval = config.poll_interval.as_millis().max(1);
    let waits = wait.as_millis().div_ceil(interval);
    let mut waited = 0;
    loop {
        if running_clients(&processes.list()?, config).is_empty() {
            return Ok(WaitResult::Exited);
        }
        if waited >= waits {
            return Ok(WaitResult::StillRuns);
        }
        clock.sleep(config.poll_interval);
        waited += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    pub(crate) fn process(pid: u32, name: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_owned(),
        }
    }

    struct SleepClock {
        slept: Cell<Duration>,
        sleeps: Cell<u32>,
    }

    impl Clock for SleepClock {
        fn now_unix(&self) -> u64 {
            0
        }
        fn sleep(&self, duration: Duration) {
            self.sleeps.set(self.sleeps.get() + 1);
            self.slept.set(self.slept.get() + duration);
        }
    }

    fn clock() -> SleepClock {
        SleepClock {
            slept: Cell::new(Duration::ZERO),
            sleeps: Cell::new(0),
        }
    }

    /// Each call gives the next list. The last list repeats.
    struct Lists(RefCell<Vec<Vec<ProcessInfo>>>);

    impl ProcessSource for Lists {
        fn list(&self) -> Result<Vec<ProcessInfo>, ProcessError> {
            let mut lists = self.0.borrow_mut();
            if lists.len() > 1 {
                Ok(lists.remove(0))
            } else {
                Ok(lists[0].clone())
            }
        }
    }

    #[test]
    fn names_match_without_case() {
        let config = RiotConfig::default();
        let list = vec![
            process(1, "riot client.EXE"),
            process(2, "valorant-win64-shipping.exe"),
            process(3, "leagueclientux.exe"),
            process(4, "notepad.exe"),
        ];
        assert_eq!(running_clients(&list, &config).len(), 2);
        assert_eq!(running_games(&list, &config)[0].pid, 2);
        assert_eq!(running_lol_clients(&list, &config)[0].pid, 3);
    }

    #[test]
    fn no_process_gives_empty_results() {
        let config = RiotConfig::default();
        assert!(running_clients(&[], &config).is_empty());
        assert!(running_games(&[], &config).is_empty());
        assert!(running_lol_clients(&[], &config).is_empty());
    }

    #[test]
    fn the_wait_ends_when_the_client_stops() {
        let config = RiotConfig::default();
        let running = vec![process(1, "Riot Client.exe")];
        let source = Lists(RefCell::new(vec![running.clone(), running, vec![]]));
        let clock = clock();
        let result = wait_for_exit(&source, &clock, &config).expect("list");
        assert_eq!(result, WaitResult::Exited);
        assert_eq!(clock.sleeps.get(), 2);
        assert_eq!(clock.slept.get(), config.poll_interval * 2);
    }

    #[test]
    fn the_wait_gives_up_after_the_wait_time_without_real_time() {
        let config = RiotConfig::default();
        let source = Lists(RefCell::new(vec![vec![process(1, "Riot Client.exe")]]));
        let clock = clock();
        let started = std::time::Instant::now();
        let result = wait_for_exit(&source, &clock, &config).expect("list");
        assert_eq!(result, WaitResult::StillRuns);
        assert_eq!(clock.slept.get(), config.exit_wait);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_zero_interval_does_not_loop_for_ever() {
        let config = RiotConfig {
            poll_interval: Duration::ZERO,
            exit_wait: Duration::from_millis(3),
            ..RiotConfig::default()
        };
        let source = Lists(RefCell::new(vec![vec![process(1, "Riot Client.exe")]]));
        let clock = clock();
        let result = wait_for_exit(&source, &clock, &config).expect("list");
        assert_eq!(result, WaitResult::StillRuns);
        assert_eq!(clock.sleeps.get(), 3);
    }
}
