//! The changes of the account list: the rules for a name, a rename and a
//! remove. The add of an account is in [`crate::riot::save`].
//!
//! The index of the vault holds the names. The key of the vault protects the
//! index against a change, so a rename and a remove need an unlock. Each
//! function examines the names before the unlock. Thus a wrong name costs no
//! gesture.

use std::fmt;

use crate::riot::config::RiotConfig;
use crate::vault::{AccountId, IndexEntry, KeySource, Vault, VaultError, VaultStore};

/// The reasons why a rename or a remove fails. The vault file is then
/// unchanged. No variant holds a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountError {
    /// The name is empty, too long, or has a control character.
    InvalidName,
    /// Another account has this name.
    NameInUse,
    /// The vault has no account with this name.
    UnknownAccount,
    /// The user cancelled the unlock.
    Cancelled,
    /// The vault failed.
    Vault(VaultError),
}

impl fmt::Display for AccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidName => "The name of the account is not valid.",
            Self::NameInUse => "Another account has this name.",
            Self::UnknownAccount => "The account is not in the vault.",
            Self::Cancelled => "The unlock was cancelled.",
            Self::Vault(error) => return write!(f, "{error} Nothing changed."),
        };
        write!(f, "{text} Nothing changed.")
    }
}

impl std::error::Error for AccountError {}

impl From<VaultError> for AccountError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Cancelled => Self::Cancelled,
            error => Self::Vault(error),
        }
    }
}

/// Tell if a name is good for an account. The limits are in the config.
pub fn is_valid_name(name: &str, config: &RiotConfig) -> bool {
    let length = name.chars().count();
    length >= config.name_min_len
        && length <= config.name_max_len
        && !name.chars().any(char::is_control)
        && !name.trim().is_empty()
}

fn find(rows: &[IndexEntry], name: &str) -> Result<AccountId, AccountError> {
    rows.iter()
        .find(|row| row.name == name)
        .map(|row| row.id)
        .ok_or(AccountError::UnknownAccount)
}

/// Examine a rename. Give the account.
fn examine_rename(rows: &[IndexEntry], from: &str, to: &str) -> Result<AccountId, AccountError> {
    let id = find(rows, from)?;
    if rows.iter().any(|row| row.id != id && row.name == to) {
        return Err(AccountError::NameInUse);
    }
    Ok(id)
}

/// Change the name of the account `from` to `to`.
///
/// The function blocks, because the unlock waits for the gesture. `on_write`
/// runs directly before the write of the vault file.
pub fn rename_account<K: KeySource, S: VaultStore>(
    vault: &Vault<K, S>,
    config: &RiotConfig,
    from: &str,
    to: &str,
    on_write: &dyn Fn(),
) -> Result<(), AccountError> {
    if !is_valid_name(to, config) {
        return Err(AccountError::InvalidName);
    }
    examine_rename(&vault.read_index()?, from, to)?;
    let mut unlocked = vault.unlock()?;
    // The gesture takes time, and the file can change. Look again.
    let id = examine_rename(&unlocked.index(), from, to)?;
    unlocked.rename(&id, to)?;
    on_write();
    Ok(vault.save(unlocked)?)
}

/// Remove the account `name` and its session from the vault. This changes
/// nothing in Riot Client.
///
/// The function blocks, because the unlock waits for the gesture. `on_write`
/// runs directly before the write of the vault file.
pub fn remove_account<K: KeySource, S: VaultStore>(
    vault: &Vault<K, S>,
    name: &str,
    on_write: &dyn Fn(),
) -> Result<(), AccountError> {
    find(&vault.read_index()?, name)?;
    let mut unlocked = vault.unlock()?;
    let id = find(&unlocked.index(), name)?;
    unlocked.remove(&id)?;
    on_write();
    Ok(vault.save(unlocked)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{CHALLENGE_LEN, KeySourceError, Session, StoreError, VaultKey};
    use std::cell::{Cell, RefCell};

    /// A key source with a counter of the gestures.
    #[derive(Default)]
    struct Keys {
        calls: Cell<u32>,
        error: Cell<Option<KeySourceError>>,
    }

    impl KeySource for Keys {
        fn derive_key(&self, _: &[u8; CHALLENGE_LEN]) -> Result<VaultKey, KeySourceError> {
            self.calls.set(self.calls.get() + 1);
            match self.error.get() {
                Some(error) => Err(error),
                None => Ok(VaultKey::new(&[0x22; 32])),
            }
        }
    }

    #[derive(Default)]
    struct Memory {
        bytes: RefCell<Option<Vec<u8>>>,
        fails: Cell<bool>,
    }

    impl VaultStore for Memory {
        fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
            Ok(self.bytes.borrow().clone())
        }

        fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
            if self.fails.get() {
                return Err(StoreError { os_code: None });
            }
            *self.bytes.borrow_mut() = Some(bytes.to_vec());
            Ok(())
        }
    }

    type TestVault = Vault<Keys, Memory>;

    fn session(puuid: &str) -> Session {
        Session {
            puuid: puuid.to_owned(),
            files: Vec::new(),
            saved_at: 1,
        }
    }

    /// A vault with the accounts `Main#EUW` and `Smurf#TR`.
    fn vault() -> TestVault {
        let vault = Vault::new(Keys::default(), Memory::default());
        vault.create().expect("create");
        let mut unlocked = vault.unlock().expect("unlock");
        unlocked.add("Main#EUW", session("puuid-1")).expect("add");
        unlocked.add("Smurf#TR", session("puuid-2")).expect("add");
        vault.save(unlocked).expect("save");
        vault.keys().calls.set(0);
        vault
    }

    fn names(vault: &TestVault) -> Vec<String> {
        let rows = vault.read_index().expect("index");
        rows.into_iter().map(|row| row.name).collect()
    }

    fn bytes(vault: &TestVault) -> Option<Vec<u8>> {
        vault.store().bytes.borrow().clone()
    }

    fn rename(vault: &TestVault, from: &str, to: &str) -> Result<(), AccountError> {
        rename_account(vault, &RiotConfig::default(), from, to, &|| ())
    }

    #[test]
    fn a_rename_changes_only_the_name() {
        let vault = vault();
        rename(&vault, "Main#EUW", "First").expect("rename");
        assert_eq!(names(&vault), ["First", "Smurf#TR"]);
        let unlocked = vault.unlock().expect("unlock");
        let id = unlocked.index()[0].id;
        assert_eq!(unlocked.session(&id).expect("session").puuid, "puuid-1");
    }

    #[test]
    fn a_wrong_name_costs_no_gesture_and_changes_nothing() {
        let vault = vault();
        let before = bytes(&vault);
        let long = "x".repeat(65);
        for (from, to, error) in [
            ("Main#EUW", "", AccountError::InvalidName),
            ("Main#EUW", "   ", AccountError::InvalidName),
            ("Main#EUW", "a\nb", AccountError::InvalidName),
            ("Main#EUW", &long, AccountError::InvalidName),
            ("Main#EUW", "Smurf#TR", AccountError::NameInUse),
            ("Other", "New", AccountError::UnknownAccount),
        ] {
            assert_eq!(rename(&vault, from, to), Err(error), "{to:?}");
        }
        assert_eq!(
            remove_account(&vault, "Other", &|| ()),
            Err(AccountError::UnknownAccount)
        );
        assert_eq!(vault.keys().calls.get(), 0);
        assert_eq!(bytes(&vault), before);
    }

    #[test]
    fn a_removed_record_is_not_in_the_vault() {
        let vault = vault();
        remove_account(&vault, "Main#EUW", &|| ()).expect("remove");
        assert_eq!(names(&vault), ["Smurf#TR"]);
        let unlocked = vault.unlock().expect("unlock");
        for row in unlocked.index() {
            assert_ne!(unlocked.session(&row.id).expect("session").puuid, "puuid-1");
        }
        // The name is in the plain index, so the bytes can prove it.
        let file = bytes(&vault).expect("file");
        assert!(!file.windows(8).any(|part| part == b"Main#EUW"));
        assert!(file.windows(8).any(|part| part == b"Smurf#TR"));
    }

    #[test]
    fn the_last_account_can_go() {
        let vault = vault();
        remove_account(&vault, "Main#EUW", &|| ()).expect("remove");
        remove_account(&vault, "Smurf#TR", &|| ()).expect("remove");
        assert!(names(&vault).is_empty());
    }

    #[test]
    fn a_cancelled_gesture_changes_nothing() {
        let vault = vault();
        let before = bytes(&vault);
        vault.keys().error.set(Some(KeySourceError::Cancelled));
        assert_eq!(
            rename(&vault, "Main#EUW", "First"),
            Err(AccountError::Cancelled)
        );
        assert_eq!(
            remove_account(&vault, "Main#EUW", &|| ()),
            Err(AccountError::Cancelled)
        );
        assert_eq!(bytes(&vault), before);
    }

    #[test]
    fn a_failed_write_keeps_the_old_vault() {
        let vault = vault();
        let before = bytes(&vault);
        vault.store().fails.set(true);
        let writes = Cell::new(0);
        let count = || writes.set(writes.get() + 1);
        assert!(matches!(
            remove_account(&vault, "Main#EUW", &count),
            Err(AccountError::Vault(VaultError::Store(_)))
        ));
        assert_eq!(writes.get(), 1, "the caller knows that a write starts");
        assert!(matches!(
            rename(&vault, "Main#EUW", "First"),
            Err(AccountError::Vault(VaultError::Store(_)))
        ));
        assert_eq!(bytes(&vault), before);
    }
}
