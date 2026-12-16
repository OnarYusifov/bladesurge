//! The close of Riot Client and of the LoL client.
//!
//! [`close_clients`] does three things in this order:
//!
//! 1. The clean close: if Riot Client runs with a live lockfile, it sends the
//!    quit call. Each failure of the call goes on to the next step.
//! 2. The wait for the exit of the client processes.
//! 3. The forced stop, in a maximum of `stop_rounds` rounds. It stops only a
//!    process whose name is in the client list, and never a process that
//!    [`is_protected`] names.
//!
//! If a client process still runs after that, the function gives an error.
//!
//! A game that runs stops the close. The function reads the process list
//! before the quit call: with a game, it sends no quit and stops no process.
//! It reads the list again before each round of the forced stop: with a game,
//! it stops no more process, but the clients are possibly partly closed.

use super::api::ApiConnector;
use super::config::{DEFAULT_GAME_PROCESSES, RiotConfig, VANGUARD_PROCESSES};
use super::lockfile::{self, LockfileSource};
use super::process::{self, Clock, ProcessError, ProcessSource, WaitResult};

/// The result of one forced stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopResult {
    /// The process was stopped.
    Stopped,
    /// The process does not exist any more.
    Gone,
    /// The process with this identifier has a different name now. The
    /// implementation did not stop it.
    NameChanged,
}

/// A stop failed. The error holds only the code of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopError {
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

/// The forced stop of one process. The app implements it.
pub trait ProcessStopper {
    /// Stop the process `pid` by force.
    ///
    /// The implementation must read the name of the process `pid` again
    /// directly before the stop, and compare it with `expected_name` without
    /// case. If the name is different, it must not stop the process and must
    /// give [`StopResult::NameChanged`]. The identifier of a process can pass
    /// to a new process.
    fn stop(&self, pid: u32, expected_name: &str) -> Result<StopResult, StopError>;
}

/// The reasons why the close fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseError {
    /// The process list cannot be read before the quit call. Nothing is
    /// closed.
    ProcessesBefore(ProcessError),
    /// A game runs at the start of the close. Nothing is closed.
    GameOpen,
    /// A game opened after the quit call. The clients are possibly partly
    /// closed.
    GameOpenLate,
    /// The process list cannot be read after the quit call.
    Processes(ProcessError),
    /// A client process still runs after all rounds.
    StillRuns,
}

/// What the close did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseReport {
    /// The app stopped at least one process by force.
    pub forced: bool,
}

/// Remove the case and the end `.exe` of a process name.
fn normal(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_owned()
}

/// Tell if a process must never reach the forced stop.
///
/// This is true for each process of Vanguard and for each game process. The
/// names of Vanguard are fixed. The names of the games are the names in the
/// config and the default names, so a change of the config cannot remove the
/// protection. The comparison ignores the case and an end `.exe`.
pub fn is_protected(name: &str, config: &RiotConfig) -> bool {
    let name = normal(name);
    VANGUARD_PROCESSES
        .iter()
        .any(|listed| normal(listed) == name)
        || DEFAULT_GAME_PROCESSES
            .iter()
            .any(|listed| normal(listed) == name)
        || config
            .game_processes
            .iter()
            .any(|listed| normal(listed) == name)
}

/// The things that the close needs.
pub struct CloseDeps<'a> {
    /// The settings.
    pub config: &'a RiotConfig,
    /// The lockfile of Riot Client.
    pub lockfile: &'a dyn LockfileSource,
    /// The process list.
    pub processes: &'a dyn ProcessSource,
    /// The local API of Riot Client.
    pub api: &'a dyn ApiConnector,
    /// The forced stop.
    pub stopper: &'a dyn ProcessStopper,
    /// The time.
    pub clock: &'a dyn Clock,
}

/// Connect to Riot Client and send the quit call, if Riot Client runs with a
/// live lockfile. Each failure gives `None`. The caller goes on.
fn quit_client(deps: &CloseDeps<'_>) -> Option<()> {
    let text = deps.lockfile.read().ok()??;
    let lock = lockfile::parse_lockfile(&text).ok()?;
    drop(text);
    let processes = deps.processes.list().ok()?;
    if !lockfile::lockfile_is_live(&lock, &processes, deps.config) {
        return None;
    }
    drop(processes);
    let api = deps.api.connect(lock.port, &lock.password).ok()?;
    drop(lock);
    api.quit().ok()
}

/// Close Riot Client and the LoL client. Read the module documentation.
pub fn close_clients(deps: &CloseDeps<'_>) -> Result<CloseReport, CloseError> {
    let config = deps.config;
    // A game stops the close before the quit call.
    let list = deps.processes.list().map_err(CloseError::ProcessesBefore)?;
    if !process::running_games(&list, config).is_empty() {
        return Err(CloseError::GameOpen);
    }
    drop(list);
    // A failure of the quit call is not an error here. The wait and the forced
    // stop below make sure of the result.
    let _ = quit_client(deps);

    let result = process::wait_for_exit(deps.processes, deps.clock, config)
        .map_err(CloseError::Processes)?;
    let rounds = match result {
        WaitResult::Exited => 0,
        WaitResult::StillRuns => config.stop_rounds,
    };

    let mut forced = false;
    for _ in 0..rounds {
        let list = deps.processes.list().map_err(CloseError::Processes)?;
        // A game that opened now stops the forced stop.
        if !process::running_games(&list, config).is_empty() {
            return Err(CloseError::GameOpenLate);
        }
        let targets: Vec<_> = process::running_clients(&list, config)
            .into_iter()
            .filter(|process| !is_protected(&process.name, config))
            .collect();
        if targets.is_empty() {
            break;
        }
        for target in targets {
            forced = true;
            // A failed stop shows at the next look at the list.
            let _ = deps.stopper.stop(target.pid, &target.name);
        }
        process::wait_for_exit_within(deps.processes, deps.clock, config, config.stop_wait)
            .map_err(CloseError::Processes)?;
    }
    // The last look. A game that opened during the close stops the switch, also
    // after a clean exit.
    let list = deps.processes.list().map_err(CloseError::Processes)?;
    if !process::running_games(&list, config).is_empty() {
        return Err(CloseError::GameOpenLate);
    }
    if process::running_clients(&list, config).is_empty() {
        Ok(CloseReport { forced })
    } else {
        Err(CloseError::StillRuns)
    }
}
