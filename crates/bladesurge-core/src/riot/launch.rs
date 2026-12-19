//! The start of Riot Client and the wait for the sign-in.
//!
//! [`ClientStarter`] starts Riot Client for a game. [`wait_for_sign_in`] then
//! looks at the lockfile and the local API until the state is clear, or until
//! the wait time ends.

use std::fmt;
use std::time::Duration;

use super::api::{ApiConnector, Puuid, SessionKind};
use super::config::RiotConfig;
use super::lockfile::{self, LockfileSource};
use super::process::{Clock, ProcessSource};

/// The game that Riot Client starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    /// League of Legends.
    Lol,
    /// VALORANT.
    Valorant,
}

impl RiotConfig {
    /// The launch arguments of Riot Client for a game.
    pub fn launch_args(&self, game: Game) -> Vec<String> {
        let product = match game {
            Game::Lol => &self.launch_lol,
            Game::Valorant => &self.launch_valorant,
        };
        vec![product.clone(), self.launch_patchline.clone()]
    }
}

/// Riot Client could not start. The error holds only the code of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartError {
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The app cannot start Riot Client.")
    }
}

impl std::error::Error for StartError {}

/// The start of Riot Client. The app implements it.
pub trait ClientStarter {
    /// Make sure that the program can start: find its path. Start nothing.
    /// The switch calls this before the first change.
    fn check(&self) -> Result<(), StartError>;

    /// Start Riot Client with no game. The app finds the path of the program.
    /// It must not wait for the exit.
    fn start_home(&self) -> Result<(), StartError>;

    /// Start Riot Client for the game with the given launch arguments. The
    /// app finds the path of the program. It must not wait for the exit.
    fn start(&self, game: Game, args: &[String]) -> Result<(), StartError>;
}

/// The result of the wait for the sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInResult {
    /// Riot Client is signed in to the selected account.
    SignedIn,
    /// Riot Client is signed in to a different account.
    OtherAccount,
    /// Riot Client shows the sign-in prompt, and it stays. The session is
    /// dead.
    DeadSession,
    /// Riot Client gave no clear answer in time.
    NotKnown,
}

/// The things that the wait needs.
pub struct SignInDeps<'a> {
    /// The settings.
    pub config: &'a RiotConfig,
    /// The lockfile.
    pub lockfile: &'a dyn LockfileSource,
    /// The process list.
    pub processes: &'a dyn ProcessSource,
    /// The local API.
    pub api: &'a dyn ApiConnector,
    /// The time.
    pub clock: &'a dyn Clock,
}

/// What one look at Riot Client shows.
enum Look {
    /// Signed in. The value tells if it is the expected account.
    SignedIn(bool),
    /// The sign-in prompt.
    Prompt,
    SecondFactor,
    /// No clear answer.
    Nothing,
}

fn look(deps: &SignInDeps<'_>, expected: &Puuid) -> Look {
    // The lockfile can be missing or old at the start. This is not an error.
    let Ok(Some(text)) = deps.lockfile.read() else {
        return Look::Nothing;
    };
    let Ok(lock) = lockfile::parse_lockfile(&text) else {
        return Look::Nothing;
    };
    drop(text);
    let Ok(processes) = deps.processes.list() else {
        return Look::Nothing;
    };
    if !lockfile::lockfile_is_live(&lock, &processes, deps.config) {
        return Look::Nothing;
    }
    drop(processes);
    let Ok(api) = deps.api.connect(lock.port, &lock.password) else {
        return Look::Nothing;
    };
    drop(lock);
    let Ok(state) = api.session_state() else {
        return Look::Nothing;
    };
    match state.kind {
        SessionKind::Authenticated => match api.active_puuid() {
            Ok(puuid) => Look::SignedIn(puuid.expose().eq_ignore_ascii_case(expected.expose())),
            Err(_) => Look::Nothing,
        },
        SessionKind::NeedsCredentials => Look::Prompt,
        SessionKind::NeedsMultifactor => Look::SecondFactor,
        SessionKind::Other => Look::Nothing,
    }
}

/// Wait until Riot Client shows a clear state, or until the wait time ends.
///
/// The sign-in prompt counts as a dead session only after it stayed for
/// `dead_session_stable`, because Riot Client can show it for a short time
/// while it restores a session. The function counts the time from the pauses,
/// so it uses no clock that runs by itself. The time of the calls adds to it.
pub fn wait_for_sign_in(deps: &SignInDeps<'_>, expected: &Puuid) -> SignInResult {
    let config = deps.config;
    let interval = config.result_poll_interval.max(Duration::from_millis(1));
    let mut elapsed = Duration::ZERO;
    let mut prompt_since: Option<Duration> = None;
    loop {
        match look(deps, expected) {
            Look::SignedIn(true) => return SignInResult::SignedIn,
            Look::SignedIn(false) => return SignInResult::OtherAccount,
            Look::Prompt | Look::SecondFactor => {
                let since = *prompt_since.get_or_insert(elapsed);
                if elapsed.saturating_sub(since) >= config.dead_session_stable {
                    return SignInResult::DeadSession;
                }
            }
            Look::Nothing => prompt_since = None,
        }
        if elapsed >= config.result_wait {
            return SignInResult::NotKnown;
        }
        deps.clock.sleep(interval);
        elapsed += interval;
    }
}

/// What the manual wait shows. Each value holds the time that is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualStep {
    /// The user signs in to Riot Client.
    SignIn(Duration),
    /// Riot Client asks for the second factor.
    SecondFactor(Duration),
    /// The sign-in is done. The app tells that Riot Client restarts.
    Notice(Duration),
}

/// Why the manual wait ended with no sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualError {
    /// The user cancelled.
    Cancelled,
    /// Riot Client is signed in to a different account.
    WrongAccount,
    /// The user did not sign in in time.
    Timeout,
}

/// Wait without a vault or a key. The caller must recheck the account
/// after the notice and again after the gesture.
pub fn wait_for_manual_sign_in(
    deps: &SignInDeps<'_>,
    expected: &Puuid,
    mut show: impl FnMut(ManualStep) -> bool,
) -> Result<(), ManualError> {
    let config = deps.config;
    let interval = config.manual_sign_in_poll.max(Duration::from_millis(1));
    let mut elapsed = Duration::ZERO;
    let start = deps.clock.now_unix();
    loop {
        let left = config.manual_sign_in_wait.saturating_sub(elapsed);
        if left.is_zero() {
            return Err(ManualError::Timeout);
        }
        let status = match look(deps, expected) {
            Look::SignedIn(true) => break,
            Look::SignedIn(false) => return Err(ManualError::WrongAccount),
            Look::SecondFactor => ManualStep::SecondFactor(left),
            Look::Nothing | Look::Prompt => ManualStep::SignIn(left),
        };
        if !show(status) {
            return Err(ManualError::Cancelled);
        }
        let wait = left.min(interval);
        deps.clock.sleep(wait);
        elapsed = (elapsed + wait).max(Duration::from_secs(
            deps.clock.now_unix().saturating_sub(start),
        ));
    }
    let mut left = config.restart_notice;
    while !left.is_zero() {
        if !show(ManualStep::Notice(left)) {
            return Err(ManualError::Cancelled);
        }
        let wait = left.min(Duration::from_secs(1));
        deps.clock.sleep(wait);
        left -= wait;
    }
    Ok(())
}
