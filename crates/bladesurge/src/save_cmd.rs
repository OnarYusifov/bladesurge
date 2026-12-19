//! The commands for the saved accounts.
//!
//! `--list-accounts` prints the names of the vault index. It needs no unlock
//! and no Windows Hello prompt.
//!
//! `--save-active <name>` closes Riot Client and saves the active account into
//! the vault. The output shows only in the debug program, because the release
//! program has no console. No text holds a PUUID, a password, a file content or
//! a path with the user name.

use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::riot_start::RiotClientStarter;
use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::{ClientStarter, SignInDeps, SignInResult};
use bladesurge_core::riot::process::Clock;
use bladesurge_core::riot::save::{
    Recovery, Reopen, SaveDeps, SaveError, SaveKind, SaveObserver, SaveOutcome, SaveReport,
    SaveStep, save_and_reopen,
};
use bladesurge_core::vault::{IndexEntry, Vault, VaultError};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use crate::config;
use crate::hello::{HelloKeySource, KeyMode};
use crate::processes::ToolhelpProcesses;
use crate::riot_api::UreqConnector;
use crate::riot_files::{RiotFiles, RiotLockfile};
use crate::riot_writer::RiotFileWriter;
use crate::single_instance;
use crate::switch_parts::RunError;
use crate::vault_file::{FileVaultStore, default_vault_path};

/// The path of the real vault file. `None` if `%LOCALAPPDATA%` is not set.
pub fn real_vault_path() -> Option<PathBuf> {
    std::env::var_os(config::LOCAL_APP_DATA_VAR)
        .map(PathBuf::from)
        .map(|local| default_vault_path(&local))
}

/// The text for each line of the account list. It holds only the names.
fn list_lines(index: &[IndexEntry]) -> Vec<String> {
    if index.is_empty() {
        return vec!["No account is saved.".to_owned()];
    }
    index.iter().map(|row| row.name.clone()).collect()
}

/// Read the names of the saved accounts. It needs no unlock and shows no
/// prompt. No vault means no account.
pub fn account_names() -> Result<Vec<String>, VaultError> {
    let path = real_vault_path().ok_or(VaultError::NoVault)?;
    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, KeyMode::OpenOnly);
    match Vault::new(keys, FileVaultStore::new(path)).read_index() {
        Ok(index) => Ok(index.into_iter().map(|entry| entry.name).collect()),
        Err(VaultError::NoVault) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Print the names of the saved accounts. Give the exit code of the program.
pub fn list_accounts() -> i32 {
    let Some(path) = real_vault_path() else {
        println!("The app cannot find the folder for the local app data.");
        return 1;
    };
    // `read_index` needs no key. The mode has no effect here.
    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, KeyMode::OpenOnly);
    let vault = Vault::new(keys, FileVaultStore::new(path));
    match vault.read_index() {
        Ok(index) => {
            for line in list_lines(&index) {
                println!("{line}");
            }
            0
        }
        Err(VaultError::NoVault) => {
            println!("No account is saved.");
            0
        }
        Err(error) => {
            println!("{error}");
            1
        }
    }
}

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs())
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// The text for a step of the save.
pub fn step_text(step: SaveStep) -> String {
    match step {
        SaveStep::ClosingClient => "The app asks Riot Client to close.".to_owned(),
        SaveStep::WaitingForExit => "The app waits for Riot Client to stop.".to_owned(),
        SaveStep::ReadingFiles => "The app reads the session files.".to_owned(),
        SaveStep::UnlockPrompt { prompt, of } => {
            format!("Windows Hello prompt {prompt} of {of} comes now. Use your gesture.")
        }
        SaveStep::Writing => "The app writes the vault.".to_owned(),
    }
}

/// The observer that prints each step. It also notes that the close began.
struct PrintObserver {
    close_began: Cell<bool>,
}

impl SaveObserver for PrintObserver {
    fn step(&self, step: SaveStep) {
        if step == SaveStep::ClosingClient {
            self.close_began.set(true);
        }
        println!("{}", step_text(step));
    }
}

/// The note for an error after the close, or `None`.
///
/// The first note is true only if the close began, the client is surely
/// closed and the save stopped before the write. The errors of the API and
/// of the wait do not give this knowledge, so they have no such note. The
/// error `QuitNotConfirmed` has its own note: the client can be open or
/// closed, and nothing is saved.
pub fn closed_note(close_began: bool, error: &SaveError) -> Option<&'static str> {
    if close_began && matches!(error, SaveError::QuitNotConfirmed) {
        return Some(
            "Riot Client can be open or closed. The session stays in the session file. Look at Riot Client.",
        );
    }
    let client_is_closed = close_began
        && matches!(
            error,
            SaveError::Files(_)
                | SaveError::NoSessionInFile
                | SaveError::SessionNotRenewed
                | SaveError::Cancelled
                | SaveError::Vault(_)
                | SaveError::NameInUse
                | SaveError::VaultChanged
        );
    client_is_closed.then_some(
        "Riot Client is closed. Nothing is saved. The session stays in the session file. Start Riot Client again.",
    )
}

/// The lines for the result of a save. `given` is the name from the command.
pub fn outcome_lines(outcome: &SaveOutcome, given: &str) -> Vec<String> {
    match outcome.kind {
        SaveKind::Added => vec![format!("The account \"{}\" is added.", outcome.name)],
        SaveKind::Replaced => {
            let mut lines = vec![format!("The account \"{}\" is replaced.", outcome.name)];
            if outcome.name != given {
                lines.push(format!(
                    "The account was saved before. The old name \"{}\" stays.",
                    outcome.name
                ));
            }
            lines
        }
    }
}

/// The line for the result of the restart of Riot Client. It is separate from
/// the line for the save. `NotAttempted` has no line.
pub fn reopen_line(reopen: Reopen) -> Option<&'static str> {
    match reopen {
        Reopen::NotAttempted => None,
        Reopen::Failed => Some("Riot Client did not reopen."),
        Reopen::Started(SignInResult::SignedIn) => {
            Some("Riot Client reopened. The account is signed in.")
        }
        Reopen::Started(_) => Some("Check your sign-in in Riot Client."),
    }
}

/// The reasons why a real save does not run or fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RealSaveError {
    /// A switch or another change runs, in the app or in a command.
    Busy,
    /// The folder for the local app data is not known.
    NoLocalAppData,
    /// The app cannot verify the path for the restart.
    NoClient,
}

/// Close Riot Client and save the active account into the real vault. The
/// command and the popup use this function. It blocks.
pub fn real_save(
    name: &str,
    observer: &dyn SaveObserver,
    recovery: Option<Recovery<'_>>,
) -> Result<SaveReport, RealSaveError> {
    let starter = starter().ok_or(RealSaveError::NoClient)?;
    starter.check().map_err(|_| RealSaveError::NoClient)?;
    let _one = single_instance::acquire(config::CHANGE_MUTEX_NAME).ok_or(RealSaveError::Busy)?;
    let local = std::env::var_os(config::LOCAL_APP_DATA_VAR)
        .map(PathBuf::from)
        .ok_or(RealSaveError::NoLocalAppData)?;
    // SAFETY: RoInitialize starts the Windows Runtime for this thread. It
    // runs before the Windows Hello call of the same thread. An error means
    // that the thread has a mode already, which is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    // A crash can leave a temporary file of a write. Remove it now. A
    // failure stops nothing.
    RiotFileWriter::from_local_app_data(&local).clean_leftovers();
    let vault_path = default_vault_path(&local);
    // A vault that exists opens only with the key that exists. A missing key
    // then gives an error and not a new key. The first save makes the vault
    // in this run, so one source that can make the key is correct there. Do
    // not copy this for a vault that exists: an unlock of such a vault must
    // use `KeyMode::OpenOnly`.
    let mode = if recovery.is_some()
        || vault_path
            .try_exists()
            .map_err(|_| RealSaveError::NoLocalAppData)?
    {
        KeyMode::OpenOnly
    } else {
        KeyMode::CreateIfMissing
    };
    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, mode);
    let vault = Vault::new(keys, FileVaultStore::new(vault_path));
    let deps = SaveDeps {
        config: &RiotConfig::default(),
        files: &RiotFiles::from_local_app_data(&local),
        lockfile: &RiotLockfile::from_local_app_data(&local),
        processes: &ToolhelpProcesses,
        api: &UreqConnector,
        clock: &SystemClock,
        observer,
    };
    Ok(save_and_reopen(&deps, &vault, name, &starter, recovery))
}

pub fn starter() -> Option<RiotClientStarter> {
    let program_data = std::env::var_os(config::PROGRAM_DATA_VAR).map(PathBuf::from)?;
    Some(RiotClientStarter::from_program_data(&program_data))
}

/// A manual wait or a later status check never opens the vault.
pub fn with_client<T>(run: impl FnOnce(&SignInDeps<'_>) -> T) -> Result<T, RealSaveError> {
    let local = std::env::var_os(config::LOCAL_APP_DATA_VAR)
        .map(PathBuf::from)
        .ok_or(RealSaveError::NoLocalAppData)?;
    Ok(run(&SignInDeps {
        config: &RiotConfig::default(),
        lockfile: &RiotLockfile::from_local_app_data(&local),
        processes: &ToolhelpProcesses,
        api: &UreqConnector,
        clock: &SystemClock,
    }))
}

/// The command `--save-active`. Give the exit code of the program: 0 for a
/// save, 1 for an error.
pub fn save_active(name: &str) -> i32 {
    let observer = PrintObserver {
        close_began: Cell::new(false),
    };
    println!(
        "This command restarts Riot Client after Windows Hello. The first save can need two gestures. Close the game first."
    );
    match real_save(name, &observer, None) {
        Ok(report) => {
            match &report.save {
                Ok(outcome) => {
                    for line in outcome_lines(outcome, name) {
                        println!("{line}");
                    }
                }
                Err(error) => {
                    println!("{error}");
                    if report.reopen == Reopen::NotAttempted
                        && let Some(note) = closed_note(observer.close_began.get(), error)
                    {
                        println!("{note}");
                    }
                }
            }
            if let Some(line) = reopen_line(report.reopen) {
                println!("{line}");
            }
            return i32::from(report.save.is_err());
        }
        Err(RealSaveError::Busy) => println!("{}", RunError::Busy),
        Err(RealSaveError::NoLocalAppData) => {
            println!("The app cannot find the folder for the local app data.");
        }
        Err(RealSaveError::NoClient) => {
            println!("The app cannot find Riot Client. Nothing changed.")
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::vault::AccountId;

    #[test]
    fn an_empty_index_says_that_no_account_is_saved() {
        assert_eq!(list_lines(&[]), vec!["No account is saved.".to_owned()]);
    }

    #[test]
    fn each_step_has_a_text() {
        assert_eq!(
            step_text(SaveStep::ClosingClient),
            "The app asks Riot Client to close."
        );
        assert_eq!(
            step_text(SaveStep::WaitingForExit),
            "The app waits for Riot Client to stop."
        );
        assert_eq!(
            step_text(SaveStep::ReadingFiles),
            "The app reads the session files."
        );
        assert_eq!(step_text(SaveStep::Writing), "The app writes the vault.");
    }

    #[test]
    fn the_prompt_text_has_the_numbers() {
        let text = step_text(SaveStep::UnlockPrompt { prompt: 2, of: 2 });
        assert!(text.starts_with("Windows Hello prompt 2 of 2 comes now."));
    }

    #[test]
    fn the_note_is_only_for_the_errors_after_the_close() {
        use bladesurge_core::riot::api::{ApiCall, ApiError, ApiErrorKind};
        use bladesurge_core::riot::files::FilesError;
        let after = [
            SaveError::Files(FilesError::TooLarge),
            SaveError::NoSessionInFile,
            SaveError::Cancelled,
            SaveError::Vault(VaultError::Decrypt),
            SaveError::NameInUse,
            SaveError::VaultChanged,
        ];
        for error in &after {
            assert!(closed_note(true, error).is_some(), "{error:?}");
            // The close did not begin: the client runs.
            assert!(closed_note(false, error).is_none(), "{error:?}");
        }
        let unknown = [
            SaveError::ClientStillRuns,
            SaveError::Api(ApiError {
                call: ApiCall::Quit,
                kind: ApiErrorKind::Other,
                status: None,
                os_code: None,
            }),
            SaveError::GameOpen,
            SaveError::InvalidName,
        ];
        for error in &unknown {
            assert!(closed_note(true, error).is_none(), "{error:?}");
        }
    }

    #[test]
    fn the_unconfirmed_close_has_a_note_that_does_not_say_closed() {
        let note = closed_note(true, &SaveError::QuitNotConfirmed).expect("note");
        assert!(note.contains("can be open or closed"));
        assert!(!note.contains("Riot Client is closed."));
        assert!(closed_note(false, &SaveError::QuitNotConfirmed).is_none());
    }

    #[test]
    fn the_note_text_says_that_nothing_is_saved() {
        let note = closed_note(true, &SaveError::NoSessionInFile).expect("note");
        assert!(note.contains("Riot Client is closed. Nothing is saved."));
        assert!(note.contains("The session stays in the session file."));
    }

    #[test]
    fn the_restart_has_its_own_line() {
        assert_eq!(reopen_line(Reopen::NotAttempted), None);
        assert_eq!(
            reopen_line(Reopen::Failed),
            Some("Riot Client did not reopen.")
        );
        assert_eq!(
            reopen_line(Reopen::Started(SignInResult::SignedIn)),
            Some("Riot Client reopened. The account is signed in.")
        );
        for result in [
            SignInResult::OtherAccount,
            SignInResult::DeadSession,
            SignInResult::NotKnown,
        ] {
            assert_eq!(
                reopen_line(Reopen::Started(result)),
                Some("Check your sign-in in Riot Client.")
            );
        }
    }

    #[test]
    fn an_added_account_has_one_line() {
        let outcome = SaveOutcome {
            name: "Main#EUW".to_owned(),
            kind: SaveKind::Added,
        };
        assert_eq!(
            outcome_lines(&outcome, "Main#EUW"),
            vec!["The account \"Main#EUW\" is added."]
        );
    }

    #[test]
    fn a_replaced_account_with_the_same_name_has_one_line() {
        let outcome = SaveOutcome {
            name: "Main#EUW".to_owned(),
            kind: SaveKind::Replaced,
        };
        assert_eq!(
            outcome_lines(&outcome, "Main#EUW"),
            vec!["The account \"Main#EUW\" is replaced."]
        );
    }

    #[test]
    fn a_replaced_account_with_a_different_name_says_that_the_old_name_stays() {
        let outcome = SaveOutcome {
            name: "Main#EUW".to_owned(),
            kind: SaveKind::Replaced,
        };
        let lines = outcome_lines(&outcome, "Other");
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("The old name \"Main#EUW\" stays."));
        assert!(!lines[1].contains("Other"));
    }

    #[test]
    fn the_list_has_one_line_for_each_name() {
        let rows = [
            IndexEntry {
                id: AccountId::from_bytes([1; 16]),
                name: "Main#EUW".to_owned(),
            },
            IndexEntry {
                id: AccountId::from_bytes([2; 16]),
                name: "Alt#EUW".to_owned(),
            },
        ];
        assert_eq!(list_lines(&rows), vec!["Main#EUW", "Alt#EUW"]);
    }
}
