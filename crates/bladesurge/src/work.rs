//! The changes of the account list from the popup: add, rename and remove.
//!
//! [`run_work`] blocks, because it waits for Riot Client and for the Windows
//! Hello gesture. Do not call it on the thread of the UI.

use bladesurge_core::riot::api::Puuid;
use bladesurge_core::riot::launch::{self, Game, ManualError, ManualStep, SignInResult};
use bladesurge_core::riot::save::{Recovery, Reopen, reopen_client};
use bladesurge_core::vault::AccountId;
use std::cell::Cell;
use std::fmt;
use std::sync::Arc;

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

/// The task keeps only the expected identity while the user signs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expired {
    pub id: AccountId,
    pub expected: Arc<Puuid>,
}

/// Use this result for a retry that must not save a second time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restart {
    pub saved: bool,
    pub game: Option<Game>,
    pub expected: Arc<Puuid>,
    pub result: Reopen,
}

/// One change of the account list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// Save the active account under this name.
    Add(String),
    Recover {
        name: String,
        game: Game,
        record: Expired,
    },
    Check(Box<Work>, Restart),
    /// Change the name of an account.
    Rename {
        from: String,
        to: String,
    },
    /// Remove an account.
    Remove(String),
}

impl Work {
    /// The name of the account that the change is for.
    pub fn account(&self) -> &str {
        match self {
            Self::Add(name) | Self::Remove(name) => name,
            Self::Rename { from, .. } => from,
            Self::Recover { name, .. } => name,
            Self::Check(previous, _) => previous.account(),
        }
    }
}

/// A step of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkStep {
    /// A step of the save of an account.
    Save(SaveStep),
    Manual(ManualStep),
    Reopening(bool),
    /// A rename or a remove asks for the gesture.
    Unlock,
    /// A rename or a remove writes the vault.
    Write,
}

impl WorkStep {
    /// Tell if the app must not quit in this step: Riot Client closes, or the
    /// vault file changes. A quit at either gesture cancels the save.
    pub fn is_critical(self) -> bool {
        !matches!(
            self,
            Self::Unlock | Self::Manual(_) | Self::Save(SaveStep::UnlockPrompt { .. })
        )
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
    Restart(Restart),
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
    NoClient,
    Manual(ManualError),
    /// The save failed. `close_began` tells that the app asked Riot Client to
    /// close before that.
    Save {
        error: SaveError,
        close_began: bool,
    },
    /// The rename or the remove failed.
    Account(AccountError),
}

/// Sends the steps of a save, and notes that the close began.
struct Steps<'a> {
    step: &'a dyn Fn(WorkStep),
    close_began: Cell<bool>,
    cancelled: &'a dyn Fn() -> bool,
}

impl SaveObserver for Steps<'_> {
    fn cancelled(&self) -> bool {
        (self.cancelled)()
    }
    fn reopening(&self, saved: bool) {
        (self.step)(WorkStep::Reopening(saved));
    }
    fn step(&self, step: SaveStep) {
        if step == SaveStep::ClosingClient {
            self.close_began.set(true);
        }
        (self.step)(WorkStep::Save(step));
    }
}

impl From<RealSaveError> for WorkError {
    fn from(error: RealSaveError) -> Self {
        match error {
            RealSaveError::Busy => Self::Busy,
            RealSaveError::NoLocalAppData => Self::NoLocalAppData,
            RealSaveError::NoClient => Self::NoClient,
        }
    }
}

fn save(
    name: &str,
    step: &dyn Fn(WorkStep),
    recovery: Option<Recovery<'_>>,
    cancelled: &dyn Fn() -> bool,
) -> Result<WorkResult, WorkError> {
    let steps = Steps {
        step,
        cancelled,
        close_began: Cell::new(false),
    };
    let game = recovery.as_ref().map(|r| r.game);
    let report = save_cmd::real_save(name, &steps, recovery)?;
    if let Some(expected) = report.expected
        && (game.is_some()
            || report.save.is_err()
            || report.reopen != Reopen::Started(SignInResult::SignedIn))
    {
        return Ok(WorkResult::Restart(Restart {
            saved: report.save.is_ok(),
            expected: Arc::new(expected),
            game,
            result: report.reopen,
        }));
    }
    let outcome = report.save.map_err(|error| WorkError::Save {
        error,
        close_began: steps.close_began.get(),
    })?;
    Ok(WorkResult::Saved(HiddenName(outcome.name), outcome.kind))
}

fn check_restart(previous: &Restart, step: &dyn Fn(WorkStep)) -> Result<WorkResult, WorkError> {
    let _one = single_instance::acquire(config::CHANGE_MUTEX_NAME).ok_or(WorkError::Busy)?;
    step(WorkStep::Reopening(previous.saved));
    let result = save_cmd::with_client(|deps| match previous.result {
        Reopen::Failed => match save_cmd::starter() {
            Some(starter) => reopen_client(deps, &starter, previous.game, &previous.expected),
            None => Reopen::Failed,
        },
        _ => Reopen::Started(launch::wait_for_sign_in(deps, &previous.expected)),
    })?;
    Ok(WorkResult::Restart(Restart {
        result,
        ..previous.clone()
    }))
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
pub fn run_work(
    work: &Work,
    step: &dyn Fn(WorkStep),
    cancelled: &dyn Fn() -> bool,
) -> Result<WorkResult, WorkError> {
    match work {
        Work::Add(name) => save(name, step, None, cancelled),
        Work::Check(_, previous) => check_restart(previous, step),
        Work::Recover { name, game, record } => {
            save_cmd::with_client(|deps| {
                launch::wait_for_manual_sign_in(deps, &record.expected, |now| {
                    step(WorkStep::Manual(now));
                    !cancelled()
                })
            })?
            .map_err(WorkError::Manual)?;
            if cancelled() {
                return Err(WorkError::Manual(ManualError::Cancelled));
            }
            save(
                name,
                step,
                Some(Recovery {
                    id: record.id,
                    expected: &record.expected,
                    game: *game,
                }),
                cancelled,
            )
        }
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
            (
                WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 2 }),
                false,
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
