//! The identity of the active account.
//!
//! [`identify_active`] tells which account is signed in to Riot Client, and
//! if its session stays after a close.
//!
//! - Riot Client runs and is signed in: the PUUID comes from the local API.
//!   If the API says that the sign-in is not kept, the session file decides:
//!   it must hold a session of this account (the rule of the save).
//! - Riot Client runs and shows a sign-in prompt: no account is active.
//! - Riot Client does not run, or it is in another state: the session file
//!   decides. If it holds a session, the PUUID is the claim `sub` of its
//!   `id_token`. If the file holds a session and the account is not known,
//!   the function gives an error.
//! - The file holds no session: no account is active.

use std::fmt;

use super::api::{ApiConnector, ApiError, Puuid, SessionKind};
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

/// Find the active account. Give `None` if no account is signed in.
pub fn identify_active(deps: &IdentityDeps<'_>) -> Result<Option<Active>, IdentityError> {
    if let Some(lock) = live_lockfile(deps)? {
        let api = deps
            .api
            .connect(lock.port, &lock.password)
            .map_err(IdentityError::Api)?;
        drop(lock);
        let state = api.session_state().map_err(IdentityError::Api)?;
        match state.kind {
            SessionKind::Authenticated => {
                let puuid = api.active_puuid().map_err(IdentityError::Api)?;
                if state.persist_login {
                    return Ok(Some(Active {
                        puuid,
                        keeps: Keeps::Yes {
                            owner_may_be_unknown: true,
                        },
                    }));
                }
                // Riot Client can tell that it does not keep a sign-in that is
                // in the file. The file decides.
                let main = files::read_main_file(deps.files, deps.clock, deps.config)
                    .map_err(IdentityError::Files)?;
                let same = main.is_some_and(|bytes| {
                    holds_session(&bytes)
                        && files::session_owner(&bytes, &puuid) == SessionOwner::Same
                });
                let keeps = if same {
                    Keeps::Yes {
                        owner_may_be_unknown: false,
                    }
                } else {
                    Keeps::No
                };
                return Ok(Some(Active { puuid, keeps }));
            }
            SessionKind::NeedsCredentials | SessionKind::NeedsMultifactor => return Ok(None),
            SessionKind::Other => {}
        }
    }
    identify_from_file(deps)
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

fn identify_from_file(deps: &IdentityDeps<'_>) -> Result<Option<Active>, IdentityError> {
    let main =
        files::read_main_file(deps.files, deps.clock, deps.config).map_err(IdentityError::Files)?;
    let Some(bytes) = main.filter(|bytes| holds_session(bytes)) else {
        return Ok(None);
    };
    let puuid = session_puuid(&bytes).ok_or(IdentityError::Unknown)?;
    Ok(Some(Active {
        puuid,
        keeps: Keeps::Yes {
            owner_may_be_unknown: false,
        },
    }))
}
