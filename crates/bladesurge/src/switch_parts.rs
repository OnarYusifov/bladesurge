//! The real parts of a switch, and the blocking function that runs it.
//!
//! [`RealParts`] owns the Windows code behind each trait of the core.
//! [`run_switch`] makes the parts, opens the vault and runs
//! `switch_account`. It has no console code: the caller gives the prompts and
//! the observer. The popup (#12) can call it from a background thread.
//!
//! The function blocks. It waits for the Windows Hello gesture, for the
//! close and for the sign-in. Do not call it on the thread of the UI.

use std::fmt;
use std::path::{Path, PathBuf};

use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::Game;
use bladesurge_core::riot::prompts::SwitchPrompts;
use bladesurge_core::riot::switch::{
    SwitchDeps, SwitchError, SwitchObserver, SwitchOutcome, switch_account,
};
use bladesurge_core::vault::Vault;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use crate::config;
use crate::hello::{HelloKeySource, KeyMode};
use crate::lol_api::LolGameflow;
use crate::processes::ToolhelpProcesses;
use crate::riot_api::UreqConnector;
use crate::riot_files::{RiotFiles, RiotLockfile};
use crate::riot_start::RiotClientStarter;
use crate::riot_writer::RiotFileWriter;
use crate::save_cmd::SystemClock;
use crate::single_instance;
use crate::stopper::ProcessKiller;
use crate::vault_file::{FileVaultStore, default_vault_path};

/// The real parts. Each part is the Windows code behind one trait.
pub struct RealParts {
    config: RiotConfig,
    files: RiotFiles,
    writer: RiotFileWriter,
    lockfile: RiotLockfile,
    processes: ToolhelpProcesses,
    stopper: ProcessKiller,
    api: UreqConnector,
    lol: LolGameflow,
    starter: RiotClientStarter,
    clock: SystemClock,
}

impl RealParts {
    /// Make the parts from the value of `%LOCALAPPDATA%` and of
    /// `%PROGRAMDATA%`. The call reads and changes nothing.
    pub fn new(local_app_data: &Path, program_data: &Path, riot_config: RiotConfig) -> Self {
        Self {
            files: RiotFiles::from_local_app_data(local_app_data),
            writer: RiotFileWriter::from_local_app_data(local_app_data),
            lockfile: RiotLockfile::from_local_app_data(local_app_data),
            processes: ToolhelpProcesses,
            stopper: ProcessKiller::new(riot_config.clone()),
            api: UreqConnector,
            lol: LolGameflow::from_program_data(program_data, riot_config.clone()),
            starter: RiotClientStarter::from_program_data(program_data),
            clock: SystemClock,
            config: riot_config,
        }
    }

    /// Remove the leftover temporary files of the writer. A failure stops
    /// nothing.
    pub fn clean_leftovers(&self) -> usize {
        self.writer.clean_leftovers()
    }

    /// The things that `switch_account` needs.
    pub fn deps<'a>(
        &'a self,
        prompts: &'a dyn SwitchPrompts,
        observer: &'a dyn SwitchObserver,
    ) -> SwitchDeps<'a> {
        SwitchDeps {
            config: &self.config,
            files: &self.files,
            writer: &self.writer,
            lockfile: &self.lockfile,
            processes: &self.processes,
            stopper: &self.stopper,
            api: &self.api,
            lol: &self.lol,
            starter: &self.starter,
            clock: &self.clock,
            prompts,
            observer,
        }
    }
}

/// The reasons why a switch does not run to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunError {
    /// Another switch or a save runs, in the app or in a command.
    Busy,
    /// The folder for the local app data is not known.
    NoLocalAppData,
    /// The folder for the program data is not known.
    NoProgramData,
    /// The switch failed.
    Switch(SwitchError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str(
                "Another switch or a save runs. Wait until it ends. Then try again. Nothing changed.",
            ),
            Self::NoLocalAppData => f.write_str(
                "The app cannot find the folder for the local app data. Nothing changed.",
            ),
            Self::NoProgramData => {
                f.write_str("The app cannot find the folder for the program data. Nothing changed.")
            }
            Self::Switch(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RunError {}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Run a switch to the account `account` and start `game`. The folders come
/// from the environment of the process.
///
/// The function blocks until the switch ends. It uses the key of Windows
/// Hello that exists. It never makes a key, because a vault that exists
/// opens only with the key that exists.
///
/// Only one switch or save runs at a time. A second one gives
/// [`RunError::Busy`] and changes nothing.
pub fn run_switch(
    account: &str,
    game: Game,
    prompts: &dyn SwitchPrompts,
    observer: &dyn SwitchObserver,
) -> Result<SwitchOutcome, RunError> {
    let _one = single_instance::acquire(config::CHANGE_MUTEX_NAME).ok_or(RunError::Busy)?;
    let local = env_path(config::LOCAL_APP_DATA_VAR).ok_or(RunError::NoLocalAppData)?;
    let program_data = env_path(config::PROGRAM_DATA_VAR).ok_or(RunError::NoProgramData)?;
    run_switch_in(
        &local,
        &program_data,
        RiotConfig::default(),
        account,
        game,
        prompts,
        observer,
    )
}

/// The same as [`run_switch`], with folders that the caller gives.
pub fn run_switch_in(
    local_app_data: &Path,
    program_data: &Path,
    riot_config: RiotConfig,
    account: &str,
    game: Game,
    prompts: &dyn SwitchPrompts,
    observer: &dyn SwitchObserver,
) -> Result<SwitchOutcome, RunError> {
    // SAFETY: RoInitialize starts the Windows Runtime for this thread. It
    // runs before the Windows Hello call of the same thread. An error means
    // that the thread has a mode already, which is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, KeyMode::OpenOnly);
    let vault = Vault::new(
        keys,
        FileVaultStore::new(default_vault_path(local_app_data)),
    );
    let parts = RealParts::new(local_app_data, program_data, riot_config);
    // A crash can leave a temporary file of a write. Remove it now.
    parts.clean_leftovers();
    switch_account(&parts.deps(prompts, observer), &vault, account, game).map_err(RunError::Switch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::riot::prompts::{Question, WaitControl};
    use bladesurge_core::riot::switch::NoSwitchObserver;
    use bladesurge_core::vault::VaultError;
    use std::cell::Cell;
    use std::time::Duration;

    struct CountingPrompts {
        calls: Cell<u32>,
    }

    impl SwitchPrompts for CountingPrompts {
        fn wait_for_game(&self, _left: Duration) -> WaitControl {
            self.calls.set(self.calls.get() + 1);
            WaitControl::Cancel
        }

        fn ask(&self, _question: Question) -> bool {
            self.calls.set(self.calls.get() + 1);
            false
        }
    }

    #[test]
    fn a_missing_vault_stops_the_switch_before_any_other_call() {
        // The folders are new and empty. The first step reads the index of
        // the vault and finds no file. No real Riot folder is used.
        let dir =
            std::env::temp_dir().join(format!("bladesurge-parts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let prompts = CountingPrompts {
            calls: Cell::new(0),
        };
        let result = run_switch_in(
            &dir.join("local"),
            &dir.join("program"),
            RiotConfig::default(),
            "Main#EUW",
            Game::Lol,
            &prompts,
            &NoSwitchObserver,
        );
        assert_eq!(
            result,
            Err(RunError::Switch(SwitchError::Vault(VaultError::NoVault)))
        );
        assert_eq!(prompts.calls.get(), 0);
        // The run wrote nothing.
        assert!(!dir.join("local").exists());
        assert!(!dir.join("program").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_removes_the_leftovers_of_the_writer_first() {
        let dir = std::env::temp_dir().join(format!(
            "bladesurge-parts-clean-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let local = dir.join("local");
        let client = local.join(config::RIOT_CLIENT_DATA_DIR);
        let lol = local.join(config::LOL_DATA_DIR);
        std::fs::create_dir_all(client.join("sub")).expect("folder");
        std::fs::create_dir_all(&lol).expect("folder");
        let name = format!("bladesurge-write-{}-1.tmp", std::process::id());
        for folder in [client.join("sub"), lol.clone()] {
            std::fs::write(folder.join(&name), b"old").expect("write");
        }
        std::fs::write(client.join("keep.txt"), b"keep").expect("write");
        let prompts = CountingPrompts {
            calls: Cell::new(0),
        };
        let result = run_switch_in(
            &local,
            &dir.join("program"),
            RiotConfig::default(),
            "Main#EUW",
            Game::Lol,
            &prompts,
            &NoSwitchObserver,
        );
        // There is no vault, so the switch stops. The cleanup ran before.
        assert!(result.is_err());
        assert!(!client.join("sub").join(&name).exists());
        assert!(!lol.join(&name).exists());
        assert!(client.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_run_errors_have_a_text_that_tells_the_state() {
        assert!(
            RunError::NoLocalAppData
                .to_string()
                .contains("Nothing changed.")
        );
        assert!(
            RunError::NoProgramData
                .to_string()
                .contains("Nothing changed.")
        );
        assert_eq!(
            RunError::Switch(SwitchError::Cancelled).to_string(),
            SwitchError::Cancelled.to_string()
        );
    }

    #[test]
    fn the_parts_make_the_deps_with_the_given_config() {
        let parts = RealParts::new(
            Path::new("C:\\synthetic-local"),
            Path::new("C:\\synthetic-program"),
            RiotConfig {
                stop_rounds: 7,
                ..RiotConfig::default()
            },
        );
        let prompts = CountingPrompts {
            calls: Cell::new(0),
        };
        let deps = parts.deps(&prompts, &NoSwitchObserver);
        assert_eq!(deps.config.stop_rounds, 7);
        assert_eq!(prompts.calls.get(), 0);
    }
}
