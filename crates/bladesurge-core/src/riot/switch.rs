//! The switch of the Riot account.
//!
//! [`switch_account`] closes Riot Client, restores the saved session of the
//! selected account and starts a game. The order of the steps is part of the
//! safety of the switch:
//!
//! 1. Find the selected account in the index of the vault. Make sure that
//!    Riot Client can start. No unlock.
//! 2. Read the processes. Wait while a game is open. Ask the question for the
//!    LoL client, if its phase needs one. No unlock yet.
//! 3. Read the identity of the active account. If its sign-in is not kept,
//!    or if Riot Client refused the session in the file, ask the question for
//!    this case.
//! 4. One unlock. Read the identity again: if it changed, stop. Examine the
//!    record of the selected account. Make sure that the active account is in
//!    the vault.
//! 5. Read the processes and the phase again, because the gesture takes time.
//!    A game that opened, or a phase that needs a question that nobody
//!    answered, stops the switch.
//! 6. Close Riot Client and the LoL client (see [`super::close`]).
//! 7. Read the live files into memory. If they hold a session of the active
//!    account, they replace its record in memory. A session in the file that
//!    nobody saves and nobody agreed to leave stops the switch.
//! 8. Write the vault. This is before the first change of a live file.
//! 9. Remove the live files, write the files of the selected account. If a
//!    write fails, put the kept files back (see [`super::restore`]).
//! 10. Drop all session data. Only the PUUID of the selected account stays.
//! 11. Start Riot Client with the launch arguments of the game.
//! 12. Wait for the sign-in and examine the result.
//!
//! Until step 6 the switch changes nothing. Between step 6 and step 9 it
//! changes no file. The result of step 12 is an outcome, not an error,
//! because the switch is done then.

use std::fmt;

use super::api::{ApiConnector, Puuid};
use super::close::{self, CloseDeps, CloseError, ProcessStopper};
use super::config::RiotConfig;
use super::files::{
    self, FilesError, SaveRoot, SessionFileSource, SessionFileWriter, SessionOwner, record_path,
};
use super::identity::{self, Identity, IdentityDeps, IdentityError, Keeps};
use super::launch::{self, ClientStarter, Game, SignInDeps, SignInResult, StartError};
use super::lockfile::LockfileSource;
use super::process::{self, Clock, ProcessError, ProcessSource};
use super::prompts::{self, GameWaitError, LolClientApi, Question, SwitchPrompts};
use super::restore::{self, RecordError, RestoreError};
use crate::vault::{AccountId, KeySource, Session, SessionFile, Vault, VaultError, VaultStore};

/// The things that the switch needs from the outside.
pub struct SwitchDeps<'a> {
    /// The settings.
    pub config: &'a RiotConfig,
    /// The read access to the session files.
    pub files: &'a dyn SessionFileSource,
    /// The write access to the session files.
    pub writer: &'a dyn SessionFileWriter,
    /// The lockfile of Riot Client.
    pub lockfile: &'a dyn LockfileSource,
    /// The process list.
    pub processes: &'a dyn ProcessSource,
    /// The forced stop.
    pub stopper: &'a dyn ProcessStopper,
    /// The local API of Riot Client.
    pub api: &'a dyn ApiConnector,
    /// The local API of the LoL client.
    pub lol: &'a dyn LolClientApi,
    /// The start of Riot Client.
    pub starter: &'a dyn ClientStarter,
    /// The time.
    pub clock: &'a dyn Clock,
    /// The place that asks Onar.
    pub prompts: &'a dyn SwitchPrompts,
    /// The place that shows the progress.
    pub observer: &'a dyn SwitchObserver,
}

/// A step of the switch, for the display of the progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchStep {
    /// The app asks for a Windows Hello gesture.
    UnlockPrompt,
    /// The app closes Riot Client.
    ClosingClient,
    /// The app restores the session.
    RestoringSession,
    /// The app waits until Riot Client signs in.
    WaitingForSignIn,
}

/// The place that shows the progress. The core prints nothing.
pub trait SwitchObserver {
    /// A step starts.
    fn step(&self, step: SwitchStep);
    /// Pass only the identity to the recovery wait. No key or session remains.
    fn expired(&self, _id: AccountId, _expected: Puuid) {}
}

/// An observer that does nothing.
pub struct NoSwitchObserver;

impl SwitchObserver for NoSwitchObserver {
    fn step(&self, _step: SwitchStep) {}
}

/// What the switch did with the session of the outgoing account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutgoingSave {
    /// No account was signed in. Nothing to save.
    NoActiveAccount,
    /// The vault holds the new session of the outgoing account.
    Saved,
    /// "Stay signed in" is off. The switch did not save the session.
    NotKept,
    /// The session file held no session after the close. The record in the
    /// vault is the old one.
    FileHadNoSession,
    /// Riot Client refused the session in the file, and Onar agreed. The
    /// switch did not save it. The vault record of the account stays.
    DeadSession,
}

/// The result of a switch that ran to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchOutcome {
    /// The state of Riot Client after the start.
    pub sign_in: SignInResult,
    /// What the switch did with the outgoing account.
    pub outgoing: OutgoingSave,
    /// The app stopped a process by force.
    pub forced_stop: bool,
}

/// The reasons why a switch fails.
///
/// No variant holds a PUUID, a token, a file content or a full path. The
/// `Display` text is a short message for Onar. Each text tells the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchError {
    /// The vault failed before the close.
    Vault(VaultError),
    /// The selected account is not in the vault.
    UnknownAccount,
    /// The user cancelled the unlock. Nothing is closed.
    Cancelled,
    /// The user answered no to a question.
    Declined,
    /// The user cancelled the wait for the game.
    WaitCancelled,
    /// A game was still open after the wait time.
    GameStillOpen,
    /// A game opened after the questions.
    GameOpened,
    /// The LoL client came into a phase that needs a question.
    PhaseChanged,
    /// The process list cannot be read. Nothing is closed.
    Processes(ProcessError),
    /// The process list cannot be read during the close, after the quit call.
    /// Riot Client is possibly closed. No file changed.
    ProcessesDuringClose(ProcessError),
    /// A game opened during the close. The clients are possibly partly closed. No
    /// file changed.
    GameOpenedDuringClose,
    /// The account in Riot Client changed during the gesture. Nothing is
    /// closed.
    IdentityChanged,
    /// Riot Client cannot start. Nothing is closed.
    ClientNotFound,
    /// The session file holds a session that nobody saves, after the close.
    /// No file changed.
    SessionFileChanged,
    /// The identity of the active account cannot be read.
    Identity(IdentityError),
    /// The active account is not in the vault.
    ActiveNotInVault,
    /// The record of the selected account is not safe to write. Nothing is
    /// closed.
    Record(RecordError),
    /// A client process still runs after the close. No file changed.
    ClientStillRuns,
    /// The live files cannot be read after the close. No file changed.
    Files(FilesError),
    /// The session file holds a different account than the active one. No
    /// file changed.
    LiveSessionOfOtherAccount,
    /// The session file does not tell whose session it holds. No file
    /// changed.
    LiveSessionOwnerUnknown,
    /// The files to write are not safe. Riot Client is closed. No file
    /// changed.
    RecordAfterClose(RecordError),
    /// The vault cannot be written. Riot Client is closed. No file changed.
    VaultWrite(VaultError),
    /// The files cannot be restored. The rollback result is in the error.
    Restore(RestoreError),
    /// Riot Client cannot start. The session is restored.
    Start(StartError),
}

impl fmt::Display for SwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Vault(error) => return error.fmt(f),
            Self::UnknownAccount => "The account is not in the vault. Nothing changed.",
            Self::Cancelled => "The unlock was cancelled. Nothing changed.",
            Self::Declined | Self::WaitCancelled => "The switch was cancelled. Nothing changed.",
            Self::GameStillOpen => {
                "A game is still open. Close the game. Then try again. Nothing changed."
            }
            Self::GameOpened => {
                "A game opened during the switch. Close the game. Then try again. Nothing changed."
            }
            Self::PhaseChanged => {
                "The League of Legends client changed its phase. Try again. Nothing changed."
            }
            Self::Processes(_) => "The app cannot read the list of the processes. Nothing changed.",
            Self::ProcessesDuringClose(_) => {
                "The app cannot read the list of the processes. Riot Client is possibly closed. No file changed."
            }
            Self::GameOpenedDuringClose => {
                "A game opened during the close. The clients are possibly partly closed. Close the game. Then try again. No file changed."
            }
            Self::IdentityChanged => {
                "The account in Riot Client changed. Try again. Nothing changed."
            }
            Self::ClientNotFound => "The app cannot find Riot Client. Nothing changed.",
            Self::SessionFileChanged => {
                "The session file changed during the switch. Riot Client is closed. No file changed."
            }
            Self::Identity(error) => {
                error.fmt(f)?;
                return f.write_str(" Nothing changed.");
            }
            Self::ActiveNotInVault => {
                "The active account is not in the vault. Add it first. Nothing changed."
            }
            Self::Record(error) => {
                error.fmt(f)?;
                return f.write_str(" Nothing changed.");
            }
            Self::ClientStillRuns => {
                "Riot Client did not close. Close it in Task Manager. Then try again. No file changed."
            }
            Self::Files(_) => {
                "The app cannot read the session files. Riot Client is closed. No file changed."
            }
            Self::LiveSessionOfOtherAccount => {
                "The session file holds a different account. Riot Client is closed. No file changed."
            }
            Self::LiveSessionOwnerUnknown => {
                "The app cannot find the account of the session file. Riot Client is closed. No file changed."
            }
            Self::RecordAfterClose(error) => {
                error.fmt(f)?;
                return f.write_str(" Riot Client is closed. No file changed.");
            }
            Self::VaultWrite(_) => {
                "The app cannot write the vault. Riot Client is closed. No file changed."
            }
            Self::Restore(error) => {
                error.fmt(f)?;
                return f.write_str(" Riot Client is closed.");
            }
            Self::Start(_) => "The app cannot start Riot Client. The session is restored.",
        };
        f.write_str(text)
    }
}

impl std::error::Error for SwitchError {}

fn unlock_error(error: VaultError) -> SwitchError {
    match error {
        VaultError::Cancelled => SwitchError::Cancelled,
        other => SwitchError::Vault(other),
    }
}

fn game_wait_error(error: GameWaitError) -> SwitchError {
    match error {
        GameWaitError::Processes(error) => SwitchError::Processes(error),
        GameWaitError::Cancelled => SwitchError::WaitCancelled,
        GameWaitError::TimedOut => SwitchError::GameStillOpen,
    }
}

/// Copy files into new buffers that erase themselves.
fn clone_files(files: &[SessionFile]) -> Vec<SessionFile> {
    files
        .iter()
        .map(|file| SessionFile {
            path: file.path.clone(),
            bytes: zeroize::Zeroizing::new(file.bytes.to_vec()),
        })
        .collect()
}

/// Switch to the account `account` and start `game`.
///
/// Read the module documentation for the order of the steps. The function
/// blocks: it waits for the gesture, for the close and for the sign-in. Do not
/// call it on the thread of the UI.
pub fn switch_account<K: KeySource, S: VaultStore>(
    deps: &SwitchDeps<'_>,
    vault: &Vault<K, S>,
    account: &str,
    game: Game,
) -> Result<SwitchOutcome, SwitchError> {
    let config = deps.config;

    // Step 1: the selected account, from the index. No unlock.
    let selected_id = find_account(vault, account)?;
    deps.starter
        .check()
        .map_err(|_| SwitchError::ClientNotFound)?;

    // Step 2: the processes and the questions.
    let list = prompts::wait_for_game_close(deps.processes, deps.clock, config, deps.prompts)
        .map_err(game_wait_error)?;
    let mut match_confirmed = false;
    if prompts::check_phase(&list, config, deps.lol).needs_question() {
        if !deps.prompts.ask(Question::MatchOpen) {
            return Err(SwitchError::Declined);
        }
        match_confirmed = true;
    }
    drop(list);

    // Step 3: the identity of the active account.
    let identity_deps = IdentityDeps {
        config,
        files: deps.files,
        lockfile: deps.lockfile,
        processes: deps.processes,
        api: deps.api,
        clock: deps.clock,
    };
    let first = identity::identify_active(&identity_deps).map_err(SwitchError::Identity)?;
    let mut dead_consent = false;
    match &first {
        Identity::Active(active) if active.keeps == Keeps::No => {
            if !deps.prompts.ask(Question::SessionNotKept) {
                return Err(SwitchError::Declined);
            }
        }
        Identity::PromptWithSession => {
            if !deps.prompts.ask(Question::SessionDead) {
                return Err(SwitchError::Declined);
            }
            dead_consent = true;
        }
        Identity::Active(_) | Identity::NoAccount => {}
    }

    // Step 4: the unlock, and the checks that need it.
    if deps.prompts.is_cancelled() {
        return Err(SwitchError::WaitCancelled);
    }
    deps.observer.step(SwitchStep::UnlockPrompt);
    let mut unlocked = vault.unlock().map_err(unlock_error)?;
    // The gesture takes time. The account must be the same.
    let again = identity::identify_again(&identity_deps).map_err(SwitchError::Identity)?;
    if !first.same_as(&again) {
        return Err(SwitchError::IdentityChanged);
    }
    drop(again);
    let active = match first {
        Identity::Active(active) => Some(active),
        Identity::NoAccount | Identity::PromptWithSession => None,
    };
    let selected = unlocked
        .session(&selected_id)
        .ok_or(SwitchError::UnknownAccount)?;
    restore::examine_record(selected, config).map_err(SwitchError::Record)?;
    let selected_puuid =
        Puuid::parse(&selected.puuid).map_err(|_| SwitchError::Record(RecordError::BadPuuid))?;
    let active_id = match &active {
        Some(active) => Some(find_active_record(&unlocked, &active.puuid)?),
        None => None,
    };

    // Step 5: look again. The gesture takes time.
    let list = deps.processes.list().map_err(SwitchError::Processes)?;
    if !process::running_games(&list, config).is_empty() {
        return Err(SwitchError::GameOpened);
    }
    if prompts::check_phase(&list, config, deps.lol).needs_question() && !match_confirmed {
        return Err(SwitchError::PhaseChanged);
    }
    drop(list);

    // Step 6: the close. This is the first change.
    if deps.prompts.is_cancelled() {
        return Err(SwitchError::WaitCancelled);
    }
    deps.observer.step(SwitchStep::ClosingClient);
    let closed = close::close_clients(&CloseDeps {
        config,
        lockfile: deps.lockfile,
        processes: deps.processes,
        api: deps.api,
        stopper: deps.stopper,
        clock: deps.clock,
    })
    .map_err(|error| match error {
        CloseError::ProcessesBefore(error) => SwitchError::Processes(error),
        CloseError::GameOpen => SwitchError::GameOpened,
        CloseError::GameOpenLate => SwitchError::GameOpenedDuringClose,
        CloseError::Processes(error) => SwitchError::ProcessesDuringClose(error),
        CloseError::StillRuns => SwitchError::ClientStillRuns,
    })?;

    // Step 7: the live files. They are also the kept files of the rollback.
    let live =
        files::read_save_files(deps.files, deps.clock, config).map_err(SwitchError::Files)?;
    let mut modified = false;
    let main_path = record_path(SaveRoot::RiotClientData, &config.session_file_name);
    let main = live
        .iter()
        .find(|file| file.path.eq_ignore_ascii_case(&main_path))
        .filter(|file| files::holds_session(&file.bytes));
    let outgoing = match (&active, active_id) {
        (Some(active), Some(active_id)) => match main {
            None => match active.keeps {
                Keeps::No => OutgoingSave::NotKept,
                Keeps::Yes { .. } => OutgoingSave::FileHadNoSession,
            },
            Some(main) => {
                // A file that a forced stop can have cut must name its owner.
                let may_be_unknown = !closed.forced
                    && matches!(
                        active.keeps,
                        Keeps::Yes {
                            owner_may_be_unknown: true
                        }
                    );
                match files::session_owner(&main.bytes, &active.puuid) {
                    SessionOwner::Same => {}
                    SessionOwner::Unknown if may_be_unknown => {}
                    SessionOwner::Unknown => return Err(SwitchError::LiveSessionOwnerUnknown),
                    SessionOwner::Different => {
                        return Err(SwitchError::LiveSessionOfOtherAccount);
                    }
                }
                let session = Session {
                    puuid: active.puuid.expose().to_owned(),
                    files: clone_files(&live),
                    saved_at: deps.clock.now_unix(),
                };
                unlocked
                    .replace(&active_id, session)
                    .map_err(SwitchError::VaultWrite)?;
                modified = true;
                OutgoingSave::Saved
            }
        },
        _ => match (main, dead_consent) {
            (None, _) => OutgoingSave::NoActiveAccount,
            (Some(_), true) => OutgoingSave::DeadSession,
            // A session that nobody saves and nobody agreed to leave.
            (Some(_), false) => return Err(SwitchError::SessionFileChanged),
        },
    };
    drop(active);

    // Take the files of the selected record out of the unlocked vault. If the
    // selected account is the active account, these are the new files.
    let to_restore = clone_files(
        &unlocked
            .session(&selected_id)
            .ok_or(SwitchError::VaultWrite(VaultError::UnknownAccount))?
            .files,
    );
    restore::examine_files(&to_restore, &selected_puuid, config)
        .map_err(SwitchError::RecordAfterClose)?;

    // Step 8: the vault comes first. A failure leaves the live files as they
    // are. The save consumes the unlocked vault and erases the key.
    if modified {
        vault.save(unlocked).map_err(SwitchError::VaultWrite)?;
    } else {
        drop(unlocked);
    }

    // Step 9: the live files.
    deps.observer.step(SwitchStep::RestoringSession);
    restore::restore_files(deps.writer, deps.clock, config, &live, &to_restore)
        .map_err(SwitchError::Restore)?;

    // Step 10: erase the session data. Only the PUUID of the selected account
    // stays.
    drop(live);
    drop(to_restore);

    // Step 11: the start.
    deps.starter
        .start(game, &config.launch_args(game))
        .map_err(SwitchError::Start)?;

    // Step 12: the result.
    deps.observer.step(SwitchStep::WaitingForSignIn);
    let sign_in = launch::wait_for_sign_in(
        &SignInDeps {
            config,
            lockfile: deps.lockfile,
            processes: deps.processes,
            api: deps.api,
            clock: deps.clock,
        },
        &selected_puuid,
    );
    if sign_in == SignInResult::DeadSession {
        deps.observer.expired(selected_id, selected_puuid);
    }
    Ok(SwitchOutcome {
        sign_in,
        outgoing,
        forced_stop: closed.forced,
    })
}

/// Find an account by its name in the index.
fn find_account<K: KeySource, S: VaultStore>(
    vault: &Vault<K, S>,
    name: &str,
) -> Result<AccountId, SwitchError> {
    let rows = vault.read_index().map_err(SwitchError::Vault)?;
    rows.iter()
        .find(|row| row.name == name)
        .map(|row| row.id)
        .ok_or(SwitchError::UnknownAccount)
}

/// Find the record of the active account in the unlocked vault.
fn find_active_record(
    unlocked: &crate::vault::UnlockedVault,
    puuid: &Puuid,
) -> Result<AccountId, SwitchError> {
    unlocked
        .index()
        .iter()
        .find(|row| {
            unlocked
                .session(&row.id)
                .is_some_and(|session| session.puuid.eq_ignore_ascii_case(puuid.expose()))
        })
        .map(|row| row.id)
        .ok_or(SwitchError::ActiveNotInVault)
}
