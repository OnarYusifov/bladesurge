//! The commands for the saved accounts.
//!
//! `--list-accounts` prints the names of the vault index. It needs no unlock
//! and no Windows Hello prompt. The output shows only in the debug program,
//! because the release program has no console.

use std::path::PathBuf;

use bladesurge_core::vault::{IndexEntry, Vault, VaultError};

use crate::config;
use crate::hello::{HelloKeySource, KeyMode};
use crate::vault_file::{FileVaultStore, default_vault_path};

/// The path of the real vault file. `None` if `%LOCALAPPDATA%` is not set.
fn real_vault_path() -> Option<PathBuf> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::vault::AccountId;

    #[test]
    fn an_empty_index_says_that_no_account_is_saved() {
        assert_eq!(list_lines(&[]), vec!["No account is saved.".to_owned()]);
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
