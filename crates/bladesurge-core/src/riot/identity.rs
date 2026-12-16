//! The identity of the active account.
//!
//! [`identify_active`] tells which account is signed in to Riot Client, and
//! if its session stays after a close.
//!
//! - Riot Client runs and is signed in: the PUUID comes from the local API.
//!   If the API says that the sign-in is not kept, the session file decides:
//!   without a session in the file the sign-in is not kept. A session of a
//!   different or an unknown account is an error (the rule of the save).
//! - Riot Client runs and shows a sign-in prompt: if the file holds no
//!   session, no account is active. If the file holds a session, the
//!   function waits until the prompt is gone, or until it stayed for
//!   `dead_session_stable`. A prompt that stays means that Riot Client
//!   refused the session ([`Identity::PromptWithSession`]).
//! - Riot Client does not run, or it is in another state: the session file
//!   decides. If it holds a session, the PUUID is the claim `sub` of its
//!   `id_token`. If the file holds a session and the account is not known,
//!   the function gives an error.
//! - The file holds no session: no account is active.

use std::fmt;

use std::time::Duration;

use super::api::{ApiConnector, ApiError, Puuid, RiotClientApi, SessionKind, SessionState};
use super::config::RiotConfig;
use super::files::{
    self, FileError, FilesError, SessionFileSource, SessionOwner, holds_session, session_puuid,
};
use super::lockfile::{self, LockfileError, LockfileSource};
use super::process::{Clock, ProcessError, ProcessSource};

/// Tell if the session of the active account stays after a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    /// The sign-in is kept. The session file holds the session after a close.
    ///
    /// If `owner_may_be_unknown` is true, a session file that does not name
    /// its account is good (the older form with the `ssid` cookie).
    Yes {
        /// A session file without a named account is good.
        owner_may_be_unknown: bool,
    },
    /// "Stay signed in" is off. The switch does not save this session.
    No,
}

/// The active account.
#[derive(Debug)]
pub struct Active {
    /// The PUUID of the account. The type shows no value in `Debug`.
    pub puuid: Puuid,
    /// Tell if the session stays.
    pub keeps: Keeps,
}

/// The reasons why the identity cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityError {
    /// The lockfile cannot be read.
    LockfileRead(FileError),
    /// The lockfile is damaged.
    LockfileDamaged(LockfileError),
    /// The process list cannot be read.
    Processes(ProcessError),
    /// A call of the local API failed.
    Api(ApiError),
    /// The session files cannot be read.
    Files(FilesError),
    /// The session file holds a session, and the app cannot find its account.
    Unknown,
    /// Riot Client is signed in without a kept sign-in, and the session file
    /// holds a session of a different account.
    SessionOfOtherAccount,
    /// Riot Client is signed in without a kept sign-in, and the session file
    /// does not tell whose session it holds.
    SessionOwnerUnknown,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::LockfileRead(_) => "The app cannot read the lockfile of Riot Client.",
            Self::LockfileDamaged(error) => error.message(),
            Self::Processes(_) => "The app cannot read the list of the processes.",
            Self::Api(_) => "The app cannot read the account of Riot Client.",
            Self::Files(_) => "The app cannot read the session file.",
            Self::Unknown => {
                "The app cannot find the active account. Start Riot Client. Then try again."
            }
            Self::SessionOfOtherAccount => "The session file holds a different account.",
            Self::SessionOwnerUnknown => "The app cannot find the account of the session file.",
        };
        f.write_str(text)
    }
}

impl std::error::Error for IdentityError {}

/// The things that the identity needs.
pub struct IdentityDeps<'a> {
    /// The settings.
    pub config: &'a RiotConfig,
    /// The session files.
    pub files: &'a dyn SessionFileSource,
    /// The lockfile.
    pub lockfile: &'a dyn LockfileSource,
    /// The process list.
    pub processes: &'a dyn ProcessSource,
    /// The local API.
    pub api: &'a dyn ApiConnector,
    /// The time.
    pub clock: &'a dyn Clock,
}

/// The result of a look at the active account.
#[derive(Debug)]
pub enum Identity {
    /// No account is signed in, and the session file holds no session.
    NoAccount,
    /// An account is signed in.
    Active(Active),
    /// Riot Client asks for a sign-in and stayed so for the stable time, but
    /// the session file holds a session. Riot Client refused that session.
    PromptWithSession,
}

impl Identity {
    /// Tell if two looks show the same state: the same PUUID and the same
    /// keep state, or the same case without an account.
    pub fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::NoAccount, Self::NoAccount)
            | (Self::PromptWithSession, Self::PromptWithSession) => true,
            (Self::Active(left), Self::Active(right)) => {
                left.puuid
                    .expose()
                    .eq_ignore_ascii_case(right.puuid.expose())
                    && left.keeps == right.keeps
            }
            _ => false,
        }
    }
}

/// Find the active account. Wait for the prompt of Riot Client to settle.
pub fn identify_active(deps: &IdentityDeps<'_>) -> Result<Identity, IdentityError> {
    identify(deps, true)
}

/// Look again at the active account and do not wait for a prompt that stays.
/// A prompt with a session in the file is the answer at once. The caller
/// compares the result with the first look ([`Identity::same_as`]).
pub fn identify_again(deps: &IdentityDeps<'_>) -> Result<Identity, IdentityError> {
    identify(deps, false)
}

fn identify(deps: &IdentityDeps<'_>, wait: bool) -> Result<Identity, IdentityError> {
    if let Some(lock) = live_lockfile(deps)? {
        let api = deps
            .api
            .connect(lock.port, &lock.password)
            .map_err(IdentityError::Api)?;
        drop(lock);
        let mut state = api.session_state().map_err(IdentityError::Api)?;
        if is_prompt(state.kind) {
            // Riot Client can show the prompt for a short time while it
            // restores a session. A file without a session needs no wait.
            if !file_holds_session(deps)? {
                return Ok(Identity::NoAccount);
            }
            match settle(deps, api.as_ref(), state, wait)? {
                Settled::Prompt => return Ok(Identity::PromptWithSession),
                Settled::State(next) => state = next,
            }
        }
        match state.kind {
            SessionKind::Authenticated => {
                let puuid = api.active_puuid().map_err(IdentityError::Api)?;
                return authenticated(deps, puuid, state.persist_login).map(Identity::Active);
            }
            // A prompt cannot be the state here: `settle` gives another one.
            SessionKind::NeedsCredentials | SessionKind::NeedsMultifactor => {
                return Ok(Identity::PromptWithSession);
            }
            SessionKind::Other => {}
        }
    }
    identify_from_file(deps)
}

fn is_prompt(kind: SessionKind) -> bool {
    matches!(
        kind,
        SessionKind::NeedsCredentials | SessionKind::NeedsMultifactor
    )
}

/// Tell if the session file holds a session.
fn file_holds_session(deps: &IdentityDeps<'_>) -> Result<bool, IdentityError> {
    let main =
        files::read_main_file(deps.files, deps.clock, deps.config).map_err(IdentityError::Files)?;
    Ok(main.is_some_and(|bytes| holds_session(&bytes)))
}

/// The end of the wait for a prompt.
enum Settled {
    /// The prompt stayed for the stable time.
    Prompt,
    /// The state is not a prompt any more.
    State(SessionState),
}

/// Wait while Riot Client shows the prompt. The wait ends when the state is
/// not a prompt, or when the prompt stayed for `dead_session_stable`. The
/// function counts the time from the pauses, as `wait_for_sign_in` does. If
/// `wait` is false, the first prompt is the answer.
fn settle(
    deps: &IdentityDeps<'_>,
    api: &dyn RiotClientApi,
    first: SessionState,
    wait: bool,
) -> Result<Settled, IdentityError> {
    let config = deps.config;
    let interval = config.result_poll_interval.max(Duration::from_millis(1));
    let mut elapsed = Duration::ZERO;
    let mut state = first;
    loop {
        if !is_prompt(state.kind) {
            return Ok(Settled::State(state));
        }
        if !wait || elapsed >= config.dead_session_stable {
            return Ok(Settled::Prompt);
        }
        deps.clock.sleep(interval);
        elapsed += interval;
        state = api.session_state().map_err(IdentityError::Api)?;
    }
}

/// The active account, when Riot Client says that it is signed in.
fn authenticated(
    deps: &IdentityDeps<'_>,
    puuid: Puuid,
    persist_login: bool,
) -> Result<Active, IdentityError> {
    if persist_login {
        return Ok(Active {
            puuid,
            keeps: Keeps::Yes {
                owner_may_be_unknown: true,
            },
        });
    }
    // Riot Client can tell that it does not keep a sign-in that is in the
    // file. The file decides, as in the save: without a session in the file
    // the sign-in is not kept. A session of a different or an unknown account
    // stops the switch.
    let main =
        files::read_main_file(deps.files, deps.clock, deps.config).map_err(IdentityError::Files)?;
    let Some(bytes) = main.filter(|bytes| holds_session(bytes)) else {
        return Ok(Active {
            puuid,
            keeps: Keeps::No,
        });
    };
    match files::session_owner(&bytes, &puuid) {
        SessionOwner::Same => Ok(Active {
            puuid,
            keeps: Keeps::Yes {
                owner_may_be_unknown: false,
            },
        }),
        SessionOwner::Different => Err(IdentityError::SessionOfOtherAccount),
        SessionOwner::Unknown => Err(IdentityError::SessionOwnerUnknown),
    }
}

/// Read the lockfile. Give it only if its client runs.
fn live_lockfile(deps: &IdentityDeps<'_>) -> Result<Option<lockfile::Lockfile>, IdentityError> {
    let Some(text) = deps.lockfile.read().map_err(IdentityError::LockfileRead)? else {
        return Ok(None);
    };
    let lock = lockfile::parse_lockfile(&text).map_err(IdentityError::LockfileDamaged)?;
    drop(text);
    let processes = deps.processes.list().map_err(IdentityError::Processes)?;
    Ok(lockfile::lockfile_is_live(&lock, &processes, deps.config).then_some(lock))
}

fn identify_from_file(deps: &IdentityDeps<'_>) -> Result<Identity, IdentityError> {
    let main =
        files::read_main_file(deps.files, deps.clock, deps.config).map_err(IdentityError::Files)?;
    let Some(bytes) = main.filter(|bytes| holds_session(bytes)) else {
        return Ok(Identity::NoAccount);
    };
    let puuid = session_puuid(&bytes).ok_or(IdentityError::Unknown)?;
    Ok(Identity::Active(Active {
        puuid,
        keeps: Keeps::Yes {
            owner_may_be_unknown: false,
        },
    }))
}
