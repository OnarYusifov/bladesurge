//! Save the active account only after the user approves the unlock.
//!
//! Check the account and the game state before and after the gesture.
//! Keep a first vault in memory until its first complete write. Stop if
//! another writer changed the vault. Only a confirmed close permits a save.
//! Check the same bytes that will go into the vault.

use std::fmt;

use super::api::{
    ApiCall, ApiConnector, ApiError, ApiErrorKind, Puuid, RiotClientApi, SessionKind,
};
use super::config::RiotConfig;
use super::files::{self, FilesError, SessionFileSource, SessionOwner};
use super::launch::{self, ClientStarter, Game, SignInDeps, SignInResult};
use super::lockfile::{self, LockfileError, LockfileSource};
use super::process::{self, Clock, ProcessError, ProcessSource, WaitResult};
use crate::vault::{AccountId, KeySource, Session, UnlockedVault, Vault, VaultError, VaultStore};

/// The things that the save needs from the outside.
pub struct SaveDeps<'a> {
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
    /// The place that shows the progress.
    pub observer: &'a dyn SaveObserver,
}

/// A step of the save, for the display of the progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveStep {
    /// The app asks Riot Client to close.
    ClosingClient,
    /// The app waits for the client processes to stop.
    WaitingForExit,
    /// The app reads the session files.
    ReadingFiles,
    /// The app asks for a Windows Hello gesture. This is prompt `prompt` of
    /// `of`. The first save of a new vault has two prompts.
    UnlockPrompt {
        /// The number of this prompt, from 1.
        prompt: u8,
        /// The number of prompts in this save.
        of: u8,
    },
    /// The app writes the vault.
    Writing,
}

/// The place that shows the progress. The core prints nothing.
pub trait SaveObserver {
    /// A step starts.
    fn step(&self, step: SaveStep);
    /// The vault has closed. Only the result and the expected identity remain.
    /// `saved` tells if the save wrote the vault.
    fn reopening(&self, _saved: bool) {}
    /// Tell if the user cancelled. The save looks before the gesture and
    /// before the close. Nothing closes after a cancel.
    fn cancelled(&self) -> bool {
        false
    }
}

/// An observer that does nothing.
pub struct NoObserver;

impl SaveObserver for NoObserver {
    fn step(&self, _step: SaveStep) {}
}

/// What the save did with the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveKind {
    /// A new record.
    Added,
    /// The save replaced the record of the same account.
    Replaced,
}

/// The result of a save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveOutcome {
    /// The name of the account in the vault.
    pub name: String,
    /// What the save did.
    pub kind: SaveKind,
}

/// The reasons why a save fails.
///
/// No variant holds a PUUID, a password, a token, a file content or a full
/// path. The `Display` text is a short message for Onar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The name of the account is not valid.
    InvalidName,
    /// The vault failed. The save changed nothing in the vault.
    Vault(VaultError),
    /// The user cancelled the unlock.
    Cancelled,
    /// The process list cannot be read.
    Processes(ProcessError),
    /// A game process runs.
    GameOpen,
    /// A process of the LoL client runs.
    LolClientOpen,
    /// The lockfile cannot be read.
    LockfileRead(files::FileError),
    /// The lockfile is damaged.
    LockfileDamaged(LockfileError),
    /// Riot Client does not run.
    ClientNotRunning,
    /// A call of the local API failed.
    Api(ApiError),
    /// No account is signed in.
    NotSignedIn,
    /// The sign-in is not kept: "Stay signed in" is off.
    StaySignedInOff,
    /// A client process still runs after the wait time.
    ClientStillRuns,
    /// The session files cannot be read.
    Files(FilesError),
    /// The session file holds no session.
    NoSessionInFile,
    /// The session in the file is of a different account than the active one.
    SessionOfOtherAccount,
    /// Riot Client tells that the sign-in is not kept, and the session file
    /// does not tell whose session it holds.
    SessionOwnerUnknown,
    /// Another account has this name.
    NameInUse,
    /// The app asked Riot Client to close and got no answer. The close is not
    /// confirmed: a client process runs, or the lockfile is still there.
    QuitNotConfirmed,
    /// A vault file appeared while the save ran.
    VaultChanged,
    /// A recovery found the old dead session in the session file. Riot Client
    /// saved no new session.
    SessionNotRenewed,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidName => "The name of the account is not valid.",
            Self::Vault(error) => return error.fmt(f),
            Self::Cancelled => "The unlock was cancelled. The app saved nothing.",
            Self::Processes(_) => "The app cannot read the list of the processes.",
            Self::GameOpen => "A game is open. Close the game. Then save the account again.",
            Self::LolClientOpen => {
                "The League of Legends client is open. Close it. Then save the account again."
            }
            Self::LockfileRead(_) => "The app cannot read the lockfile of Riot Client.",
            Self::LockfileDamaged(error) => error.message(),
            Self::ClientNotRunning => {
                "Riot Client does not run. Start it and sign in. Then save the account again."
            }
            Self::Api(error) => return write_api_error(f, error),
            Self::NotSignedIn => "No account is signed in. Sign in. Then save the account.",
            Self::StaySignedInOff => {
                "Riot Client does not keep the sign-in. Sign out. Then sign in with \"Stay signed in\"."
            }
            Self::ClientStillRuns => "Riot Client did not close. Close it by hand. Then try again.",
            Self::Files(FilesError::TooManyFiles) => "The session has too many files.",
            Self::Files(FilesError::TooLarge) => "The session files are too large.",
            Self::Files(FilesError::BadPath) => "A session file has a wrong path.",
            Self::Files(FilesError::Source(_)) => "The app cannot read a session file.",
            Self::NoSessionInFile => {
                "Riot Client did not save a session. Sign in with \"Stay signed in\". Then save the account again."
            }
            Self::SessionOfOtherAccount => {
                "The session file holds a different account. Nothing is saved. Sign in with \"Stay signed in\". Then save the account again."
            }
            Self::SessionOwnerUnknown => {
                "The app cannot find the account of the session file. Nothing is saved."
            }
            Self::NameInUse => "Another account has this name. Use a different name.",
            Self::QuitNotConfirmed => {
                "The app asked Riot Client to close. Riot Client gave no answer. It can still close. Nothing is saved. Look at Riot Client. Then save the account again."
            }
            Self::VaultChanged => {
                "A vault file appeared during the save. Nothing is saved. Do the save again."
            }
            Self::SessionNotRenewed => {
                "Riot Client saved no new session. Sign in again and select \"Stay signed in\"."
            }
        };
        f.write_str(text)
    }
}

impl std::error::Error for SaveError {}

/// Write the text of an API error: the call, the kind in words, and the status
/// or the code of the system if there is one. These values are not secret.
fn write_api_error(f: &mut fmt::Formatter<'_>, error: &ApiError) -> fmt::Result {
    let call = match error.call {
        ApiCall::Connect => "The app cannot connect to Riot Client.",
        ApiCall::SessionState => "The app cannot read the sign-in state of Riot Client.",
        ApiCall::ActivePuuid => "The app cannot read the account of Riot Client.",
        ApiCall::Quit => "The app cannot ask Riot Client to close.",
    };
    let kind = match error.kind {
        ApiErrorKind::Unreachable => "no connection",
        ApiErrorKind::Timeout => "no answer in time",
        ApiErrorKind::Closed => "the connection closed",
        ApiErrorKind::Status => "bad HTTP status",
        ApiErrorKind::BadAnswer => "bad answer",
        ApiErrorKind::Other => "other failure",
    };
    write!(f, "{call} Reason: {kind}")?;
    let mut details = Vec::new();
    if let Some(status) = error.status {
        details.push(format!("status {status}"));
    }
    if let Some(code) = error.os_code {
        details.push(format!("system code {code}"));
    }
    if !details.is_empty() {
        write!(f, " ({})", details.join(", "))?;
    }
    f.write_str(".")
}

fn vault_error(error: VaultError) -> SaveError {
    match error {
        VaultError::Cancelled => SaveError::Cancelled,
        other => SaveError::Vault(other),
    }
}

fn validate_name(name: &str, config: &RiotConfig) -> Result<(), SaveError> {
    if crate::accounts::is_valid_name(name, config) {
        Ok(())
    } else {
        Err(SaveError::InvalidName)
    }
}

/// Make sure that a session in the session file is of the active account.
///
/// `persist_login` is the answer of Riot Client. If it is true, a file that
/// does not name its account is good (the older form with the `ssid` cookie).
fn check_owner(bytes: &[u8], puuid: &Puuid, persist_login: bool) -> Result<(), SaveError> {
    match files::session_owner(bytes, puuid) {
        SessionOwner::Same => Ok(()),
        SessionOwner::Different => Err(SaveError::SessionOfOtherAccount),
        SessionOwner::Unknown if persist_login => Ok(()),
        SessionOwner::Unknown => Err(SaveError::SessionOwnerUnknown),
    }
}

/// Tell if the main session file of a record has exactly these bytes.
///
/// The function borrows from the unlocked vault. It makes no copy.
fn record_main_equals(unlocked: &UnlockedVault, id: &AccountId, path: &str, bytes: &[u8]) -> bool {
    unlocked.session(id).is_some_and(|session| {
        session
            .files
            .iter()
            .find(|file| file.path.eq_ignore_ascii_case(path))
            .is_some_and(|file| file.bytes.as_slice() == bytes)
    })
}

/// Save the active Riot account into the vault.
///
/// Read the module documentation for the order of the steps. The function
/// sends no forced stop. The `name` is used only for a new account. A record
/// with the same PUUID keeps its own name.
pub fn save_active<K: KeySource, S: VaultStore>(
    deps: &SaveDeps<'_>,
    vault: &Vault<K, S>,
    name: &str,
) -> Result<SaveOutcome, SaveError> {
    save_checked(deps, vault, name, None, &mut None)
}

/// Recovery must update exactly the record selected by the original switch.
pub struct Recovery<'a> {
    /// The record that the save renews.
    pub id: AccountId,
    /// The account that must be signed in. Its PUUID is the key of the record.
    pub expected: &'a Puuid,
    /// The game that Riot Client opens after the save.
    pub game: Game,
}

/// What the app did to open Riot Client after a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reopen {
    /// No confirmed close. Never start a second client.
    NotAttempted,
    /// The app could not open Riot Client, or a game or a LoL client runs.
    Failed,
    /// Riot Client runs. The value is the state of the sign-in.
    Started(SignInResult),
}

/// The two results of a save and the restart. They are independent.
pub struct SaveReport {
    /// The result of the save.
    pub save: Result<SaveOutcome, SaveError>,
    /// The result of the restart of Riot Client.
    pub reopen: Reopen,
    /// The account that was signed in at the close. It is `None` if the
    /// client did not close.
    pub expected: Option<Puuid>,
}

/// Use the same transaction for a manual save and recovery. Let the unlocked
/// vault and all session buffers drop before starting the client.
pub fn save_and_reopen<K: KeySource, S: VaultStore>(
    deps: &SaveDeps<'_>,
    vault: &Vault<K, S>,
    name: &str,
    starter: &dyn ClientStarter,
    recovery: Option<Recovery<'_>>,
) -> SaveReport {
    let mut closed_for = None;
    let save = save_checked(deps, vault, name, recovery.as_ref(), &mut closed_for);
    let Some(expected) = closed_for else {
        return SaveReport {
            save,
            reopen: Reopen::NotAttempted,
            expected: None,
        };
    };
    deps.observer.reopening(save.is_ok());
    let sign_in = SignInDeps {
        config: deps.config,
        lockfile: deps.lockfile,
        processes: deps.processes,
        api: deps.api,
        clock: deps.clock,
    };
    let reopen = reopen_client(&sign_in, starter, recovery.map(|r| r.game), &expected);
    SaveReport {
        save,
        reopen,
        expected: Some(expected),
    }
}

/// Open Riot Client after a save, and wait for the sign-in.
///
/// If a game or a LoL client runs, start nothing and return `Failed`. If only
/// Riot Client runs, start nothing and wait for the sign-in. Never start a
/// second client.
pub fn reopen_client(
    deps: &SignInDeps<'_>,
    starter: &dyn ClientStarter,
    game: Option<Game>,
    expected: &Puuid,
) -> Reopen {
    let Ok(list) = deps.processes.list() else {
        return Reopen::Failed;
    };
    if !process::running_games(&list, deps.config).is_empty()
        || !process::running_lol_clients(&list, deps.config).is_empty()
    {
        return Reopen::Failed;
    }
    if !process::running_clients(&list, deps.config).is_empty() {
        return Reopen::Started(launch::wait_for_sign_in(deps, expected));
    }
    let started = match game {
        Some(game) => starter.start(game, &deps.config.launch_args(game)),
        None => starter.start_home(),
    };
    match started {
        Err(_) => Reopen::Failed,
        Ok(()) => Reopen::Started(launch::wait_for_sign_in(deps, expected)),
    }
}

fn save_checked<K: KeySource, S: VaultStore>(
    deps: &SaveDeps<'_>,
    vault: &Vault<K, S>,
    name: &str,
    recovery: Option<&Recovery<'_>>,
    closed_for: &mut Option<Puuid>,
) -> Result<SaveOutcome, SaveError> {
    let config = deps.config;
    validate_name(name, config)?;

    // A damaged vault stops the save before the close.
    let vault_exists = match vault.read_index() {
        Ok(_) => true,
        Err(VaultError::NoVault) => false,
        Err(error) => return Err(vault_error(error)),
    };

    let snapshot = || {
        vault
            .store()
            .read()
            .map_err(|error| vault_error(error.into()))
    };
    let before = snapshot()?;
    if before.is_some() != vault_exists {
        return Err(SaveError::VaultChanged);
    }
    if recovery.is_some() && !vault_exists {
        return Err(SaveError::VaultChanged);
    }
    let (_, expected, _) = signed_in(deps)?;
    if recovery.is_some_and(|r| !r.expected.expose().eq_ignore_ascii_case(expected.expose())) {
        return Err(SaveError::SessionOfOtherAccount);
    }
    if deps.observer.cancelled() {
        return Err(SaveError::Cancelled);
    }
    deps.observer.step(SaveStep::UnlockPrompt {
        prompt: 1,
        of: if vault_exists { 1 } else { 2 },
    });
    let mut unlocked = if vault_exists {
        vault.unlock()
    } else {
        vault.prepare_first_save(|| {
            deps.observer
                .step(SaveStep::UnlockPrompt { prompt: 2, of: 2 })
        })
    }
    .map_err(vault_error)?;
    if before != snapshot()? {
        return Err(SaveError::VaultChanged);
    }
    let rows = unlocked.index();
    let existing = rows.iter().find(|row| {
        unlocked
            .session(&row.id)
            .is_some_and(|session| session.puuid.eq_ignore_ascii_case(expected.expose()))
    });
    if let Some(recovery) = recovery
        && !existing.is_some_and(|row| row.id == recovery.id && row.name == name)
    {
        return Err(SaveError::VaultChanged);
    }
    if existing.is_none() && rows.iter().any(|row| row.name == name) {
        return Err(SaveError::NameInUse);
    }
    let (api, puuid, persist_login) = signed_in(deps)?;
    if !puuid.expose().eq_ignore_ascii_case(expected.expose()) {
        return Err(SaveError::SessionOfOtherAccount);
    }

    let path = files::record_path(files::SaveRoot::RiotClientData, &config.session_file_name);
    // A recovery must not save the dead session again. If Riot Client does
    // not keep the sign-in, the file can still be the dead copy that the
    // switch restored. Stop before the close.
    if let Some(recovery) = recovery
        && !persist_login
        && let Some(bytes) =
            files::read_main_file(deps.files, deps.clock, config).map_err(SaveError::Files)?
        && record_main_equals(&unlocked, &recovery.id, &path, &bytes)
    {
        return Err(SaveError::StaySignedInOff);
    }

    if deps.observer.cancelled() {
        return Err(SaveError::Cancelled);
    }
    // From here on, the client closes. This is the first change.
    deps.observer.step(SaveStep::ClosingClient);
    let quit_result = api.quit();
    drop(api);
    // A close of the client can cut the connection before the answer. Wait
    // for the exit in that case, and prove the close below. Each other error
    // stops the save at once.
    let quit_unconfirmed = match quit_result {
        Ok(()) => false,
        Err(error) if matches!(error.kind, ApiErrorKind::Closed | ApiErrorKind::Timeout) => true,
        Err(error) => return Err(SaveError::Api(error)),
    };
    deps.observer.step(SaveStep::WaitingForExit);
    match process::wait_for_exit(deps.processes, deps.clock, config)
        .map_err(SaveError::Processes)?
    {
        WaitResult::Exited => {}
        WaitResult::StillRuns if quit_unconfirmed => return Err(SaveError::QuitNotConfirmed),
        WaitResult::StillRuns => return Err(SaveError::ClientStillRuns),
    }
    // A clean close removes the lockfile. A crash leaves it. Without the
    // answer of the client, the lockfile is the proof of a clean close.
    if quit_unconfirmed && !matches!(deps.lockfile.read(), Ok(None)) {
        return Err(SaveError::QuitNotConfirmed);
    }

    *closed_for = Some(expected);
    deps.observer.step(SaveStep::ReadingFiles);
    let session_files =
        files::read_save_files(deps.files, deps.clock, config).map_err(SaveError::Files)?;
    let main = session_files
        .iter()
        .find(|f| f.path.eq_ignore_ascii_case(&path))
        .filter(|f| files::holds_session(&f.bytes))
        .ok_or(SaveError::NoSessionInFile)?;
    check_owner(&main.bytes, &puuid, persist_login && recovery.is_none())?;
    // The file must be a new session. The old record stays in the vault.
    if let Some(recovery) = recovery
        && record_main_equals(&unlocked, &recovery.id, &path, &main.bytes)
    {
        return Err(SaveError::SessionNotRenewed);
    }
    if before != snapshot()? {
        return Err(SaveError::VaultChanged);
    }
    let session = Session {
        puuid: puuid.expose().to_owned(),
        files: session_files,
        saved_at: deps.clock.now_unix(),
    };
    let outcome = match existing {
        Some(row) => {
            unlocked
                .replace(&row.id, session)
                .map_err(SaveError::Vault)?;
            SaveOutcome {
                name: row.name.clone(),
                kind: SaveKind::Replaced,
            }
        }
        None => {
            unlocked.add(name, session).map_err(SaveError::Vault)?;
            SaveOutcome {
                name: name.to_owned(),
                kind: SaveKind::Added,
            }
        }
    };

    deps.observer.step(SaveStep::Writing);
    vault.save(unlocked).map_err(vault_error)?;
    Ok(outcome)
}

/// Reconnect each time. The user can change accounts or restart the client
/// while the Windows Hello prompt is open.
fn signed_in<'a>(
    deps: &'a SaveDeps<'_>,
) -> Result<(Box<dyn RiotClientApi + 'a>, Puuid, bool), SaveError> {
    let config = deps.config;
    let processes = deps.processes.list().map_err(SaveError::Processes)?;
    if !process::running_games(&processes, config).is_empty() {
        return Err(SaveError::GameOpen);
    }
    if !process::running_lol_clients(&processes, config).is_empty() {
        return Err(SaveError::LolClientOpen);
    }

    let text = deps
        .lockfile
        .read()
        .map_err(SaveError::LockfileRead)?
        .ok_or(SaveError::ClientNotRunning)?;
    let lock = lockfile::parse_lockfile(&text).map_err(SaveError::LockfileDamaged)?;
    drop(text);
    if !lockfile::lockfile_is_live(&lock, &processes, config) {
        return Err(SaveError::ClientNotRunning);
    }
    drop(processes);

    let api = deps
        .api
        .connect(lock.port, &lock.password)
        .map_err(SaveError::Api)?;
    drop(lock);
    let state = api.session_state().map_err(SaveError::Api)?;
    if state.kind != SessionKind::Authenticated {
        return Err(SaveError::NotSignedIn);
    }
    let puuid = api.active_puuid().map_err(SaveError::Api)?;
    // Riot Client can tell that it does not keep a sign-in that is in the
    // session file. The file then decides, before the close.
    if !state.persist_login {
        let main =
            files::read_main_file(deps.files, deps.clock, config).map_err(SaveError::Files)?;
        match main {
            Some(bytes) if files::holds_session(&bytes) => check_owner(&bytes, &puuid, false)?,
            _ => return Err(SaveError::StaySignedInOff),
        }
    }

    // Look again. A game can start while the app asks the client. The match
    // can be in progress only some seconds later, but the close is not safe.
    let processes = deps.processes.list().map_err(SaveError::Processes)?;
    if !process::running_games(&processes, config).is_empty() {
        return Err(SaveError::GameOpen);
    }
    if !process::running_lol_clients(&processes, config).is_empty() {
        return Err(SaveError::LolClientOpen);
    }
    drop(processes);

    Ok((api, puuid, state.persist_login))
}
