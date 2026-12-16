//! The changes of the account list from the popup: add, rename and remove.
//!
//! [`run_work`] blocks, because it waits for Riot Client and for the Windows
//! Hello gesture. Do not call it on the thread of the UI.

use std::cell::Cell;
use std::fmt;

use bladesurge_core::accounts::{AccountError, remove_account, rename_account};
use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::save::{SaveError, SaveKind, SaveObserver, SaveStep};
use bladesurge_core::vault::Vault;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use crate::config;
use crate::hello::{HelloKeySource, KeyMode};
use crate::save_cmd::{self, RealSaveError};
use crate::single_instance;
use crate::vault_file::FileVaultStore;

type RealVault = Vault<HelloKeySource, FileVaultStore>;

/// One change of the account list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// Save the active account under this name.
    Add(String),
    /// Change the name of an account.
    Rename { from: String, to: String },
    /// Remove an account.
    Remove(String),
}

impl Work {
    /// The name of the account that the change is for.
    pub fn account(&self) -> &str {
        match self {
            Self::Add(name) | Self::Remove(name) => name,
            Self::Rename { from, .. } => from,
        }
    }
}

/// A step of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkStep {
    /// A step of the save of an account.
    Save(SaveStep),
    /// A rename or a remove asks for the gesture.
    Unlock,
    /// A rename or a remove writes the vault.
    Write,
}

impl WorkStep {
    /// Tell if the app must not quit in this step: Riot Client closes, or the
    /// vault file changes. A quit at a gesture is the same as a cancel. The
    /// first gesture of two is different: the save makes the vault file
    /// directly after it, with no other step.
    pub fn is_critical(self) -> bool {
        match self {
            Self::Unlock => false,
            Self::Save(SaveStep::UnlockPrompt { prompt, of }) => prompt < of,
            _ => true,
        }
    }
}

/// The name of an account in an event. The debug text hides it, because the
/// events go into the log.
#[derive(Clone, PartialEq, Eq)]
pub struct HiddenName(pub String);

impl fmt::Debug for HiddenName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(name)")
    }
}

/// The good result of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkResult {
    /// The account is in the vault. The name is the name in the vault.
    Saved(HiddenName, SaveKind),
    Renamed,
    Removed,
}

/// The reasons why a change fails. No variant holds a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkError {
    /// A switch or another change runs, in the app or in a command.
    Busy,
    /// The folder for the local app data is not known.
    NoLocalAppData,
    /// The save failed. `close_began` tells that the app asked Riot Client to
    /// close before that.
    Save { error: SaveError, close_began: bool },
    /// The rename or the remove failed.
    Account(AccountError),
}

/// Sends the steps of a save, and notes that the close began.
struct Steps<'a> {
    step: &'a dyn Fn(WorkStep),
    close_began: Cell<bool>,
}

impl SaveObserver for Steps<'_> {
    fn step(&self, step: SaveStep) {
        if step == SaveStep::ClosingClient {
            self.close_began.set(true);
        }
        (self.step)(WorkStep::Save(step));
    }
}

/// Save the active account.
fn add(name: &str, step: &dyn Fn(WorkStep)) -> Result<WorkResult, WorkError> {
    let steps = Steps {
        step,
        close_began: Cell::new(false),
    };
    match save_cmd::real_save(name, &steps) {
        Ok(outcome) => Ok(WorkResult::Saved(HiddenName(outcome.name), outcome.kind)),
        Err(RealSaveError::Busy) => Err(WorkError::Busy),
        Err(RealSaveError::NoLocalAppData) => Err(WorkError::NoLocalAppData),
        Err(RealSaveError::Save(error)) => Err(WorkError::Save {
            error,
            close_began: steps.close_began.get(),
        }),
    }
}

/// Open the real vault and change it.
fn change(
    step: &dyn Fn(WorkStep),
    run: impl FnOnce(&RealVault, &dyn Fn()) -> Result<(), AccountError>,
) -> Result<(), WorkError> {
    let _one = single_instance::acquire(config::CHANGE_MUTEX_NAME).ok_or(WorkError::Busy)?;
    let path = save_cmd::real_vault_path().ok_or(WorkError::NoLocalAppData)?;
    // SAFETY: RoInitialize starts the Windows Runtime for this thread. It
    // runs before the Windows Hello call of the same thread. An error means
    // that the thread has a mode already, which is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, KeyMode::OpenOnly);
    let vault = Vault::new(keys, FileVaultStore::new(path));
    step(WorkStep::Unlock);
    run(&vault, &|| step(WorkStep::Write)).map_err(WorkError::Account)
}

/// Run a change with the real vault and the real Riot Client.
pub fn run_work(work: &Work, step: &dyn Fn(WorkStep)) -> Result<WorkResult, WorkError> {
    match work {
        Work::Add(name) => add(name, step),
        Work::Rename { from, to } => change(step, |vault, on_write| {
            rename_account(vault, &RiotConfig::default(), from, to, on_write)
        })
        .map(|()| WorkResult::Renamed),
        Work::Remove(name) => change(step, |vault, on_write| {
            remove_account(vault, name, on_write)
        })
        .map(|()| WorkResult::Removed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_text_of_a_result_has_no_name() {
        let result = WorkResult::Saved(HiddenName("Main#EUW".to_owned()), SaveKind::Added);
        assert_eq!(format!("{result:?}"), "Saved((name), Added)");
    }

    #[test]
    fn the_app_can_quit_only_at_a_gesture() {
        for (step, critical) in [
            (WorkStep::Save(SaveStep::ClosingClient), true),
            (WorkStep::Save(SaveStep::WaitingForExit), true),
            (WorkStep::Save(SaveStep::ReadingFiles), true),
            (
                WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }),
                false,
            ),
            // The first save makes the vault file after the first gesture.
            (
                WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 2 }),
                true,
            ),
            (
                WorkStep::Save(SaveStep::UnlockPrompt { prompt: 2, of: 2 }),
                false,
            ),
            (WorkStep::Save(SaveStep::Writing), true),
            (WorkStep::Unlock, false),
            (WorkStep::Write, true),
        ] {
            assert_eq!(step.is_critical(), critical, "{step:?}");
        }
    }
}
