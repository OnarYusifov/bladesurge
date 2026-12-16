//! The questions before a switch.
//!
//! The core decides when to ask. The command (now) and the popup (#12)
//! implement [`SwitchPrompts`] and show the text.
//!
//! - A game is open: [`wait_for_game_close`] waits until the game is gone.
//!   The prompt can cancel during the wait.
//! - The LoL client is in a phase that needs a question, or the phase cannot
//!   be read: [`Question::MatchOpen`]. In the lobby the core does not ask.
//! - The active account does not stay signed in: [`Question::SessionNotKept`].
//! - Riot Client asks for a sign-in, and the session file holds a session
//!   that Riot Client refused: [`Question::SessionDead`].

use std::time::Duration;

use super::config::RiotConfig;
use super::process::{self, Clock, ProcessError, ProcessInfo, ProcessSource};

/// A question for Onar. The answer is yes or no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// A champion select or a match can be open. Close it and switch?
    MatchOpen,
    /// The active account does not stay signed in, so the switch does not
    /// save its session. Switch?
    SessionNotKept,
    /// Riot Client asks for a sign-in, and the session file holds a session.
    /// Riot Client refused that session. The switch does not save it, and the
    /// vault keeps the old record of that account. Continue?
    SessionDead,
}

/// The answer of the prompt during the wait for a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitControl {
    /// Wait on.
    Continue,
    /// Cancel the switch.
    Cancel,
}

/// The place that asks Onar. The core prints nothing.
pub trait SwitchPrompts {
    /// A game is open and the switch waits. The core calls this at each look
    /// at the game processes. `left` is the time that is left. Show it.
    fn wait_for_game(&self, left: Duration) -> WaitControl;

    /// Ask a question. Give true for yes.
    fn ask(&self, question: Question) -> bool;

    /// Tell if Onar cancelled. The core looks at this directly before the
    /// unlock and directly before the close, because a cancel of the wait can
    /// come after the last look at the game. A prompt that cannot get such a
    /// late cancel keeps the default.
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// The phase of the LoL client could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhaseError;

/// The local API of the LoL client. The app implements it.
pub trait LolClientApi {
    /// `GET /lol-gameflow/v1/gameflow-phase`. Give the phase as plain text,
    /// for example `ChampSelect`, without the JSON quotes. The core calls this
    /// only while a LoL client process runs.
    fn gameflow_phase(&self) -> Result<String, PhaseError>;
}

/// The result of a look at the LoL client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseCheck {
    /// No LoL client process runs. The core did not call the API.
    NoClient,
    /// The client runs in a phase that needs no question (for example the
    /// lobby).
    Quiet,
    /// The client is in a phase of the list.
    NeedsQuestion,
    /// The phase cannot be read, so the app asks.
    Unreadable,
}

impl PhaseCheck {
    /// Tell if the app must ask before the close.
    pub fn needs_question(self) -> bool {
        matches!(self, Self::NeedsQuestion | Self::Unreadable)
    }
}

/// Look at the LoL client. `processes` is a list that the caller just read.
pub fn check_phase(
    processes: &[ProcessInfo],
    config: &RiotConfig,
    lol: &dyn LolClientApi,
) -> PhaseCheck {
    if process::running_lol_clients(processes, config).is_empty() {
        return PhaseCheck::NoClient;
    }
    let Ok(phase) = lol.gameflow_phase() else {
        return PhaseCheck::Unreadable;
    };
    let phase = phase.trim().trim_matches('"').trim();
    if phase.is_empty() {
        return PhaseCheck::Unreadable;
    }
    if config
        .question_phases
        .iter()
        .any(|listed| listed.eq_ignore_ascii_case(phase))
    {
        PhaseCheck::NeedsQuestion
    } else {
        PhaseCheck::Quiet
    }
}

/// Why the wait for a game ended without a close of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameWaitError {
    /// The process list cannot be read.
    Processes(ProcessError),
    /// The prompt cancelled the wait.
    Cancelled,
    /// The game was still open after the wait time.
    TimedOut,
}

/// Wait until no game process runs. Give the last process list.
///
/// If no game runs, the function gives the list at once and does not call the
/// prompt. Otherwise it calls the prompt at each look. The wait time and the
/// time between two looks come from the config.
pub fn wait_for_game_close(
    processes: &dyn ProcessSource,
    clock: &dyn Clock,
    config: &RiotConfig,
    prompts: &dyn SwitchPrompts,
) -> Result<Vec<ProcessInfo>, GameWaitError> {
    let mut left = config.game_wait;
    loop {
        let list = processes.list().map_err(GameWaitError::Processes)?;
        if process::running_games(&list, config).is_empty() {
            return Ok(list);
        }
        if left.is_zero() {
            return Err(GameWaitError::TimedOut);
        }
        if prompts.wait_for_game(left) == WaitControl::Cancel {
            return Err(GameWaitError::Cancelled);
        }
        clock.sleep(config.game_poll_interval);
        left = left.saturating_sub(config.game_poll_interval.max(Duration::from_millis(1)));
    }
}
