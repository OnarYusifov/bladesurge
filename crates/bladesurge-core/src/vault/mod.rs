//! The vault: the sessions of the accounts, encrypted in one file.
//!
//! The core reaches Windows Hello and the file only through two traits:
//! [`KeySource`] and [`VaultStore`]. The format is in [`format`].
//!
//! One operation (an unlock and a save) needs one key call, that is one
//! Windows Hello gesture. [`UnlockedVault`] holds the key. A save consumes it.
//!
//! Memory rules:
//! - The key, the decrypted buffer and the sessions are erased on drop.
//! - A buffer with decrypted data has its full size at the start. It never
//!   grows by reallocation, because the old allocation would keep the data.
//! - The decryption is in place. The plain text stays in one buffer.
//! - No secret type has a `Debug` that shows the secret. No type with a secret
//!   has `Serialize`, except the private wire types of the vault encoding.
//! - The key is never in a `static`.

mod error;
mod format;
mod key;
mod record;
mod store;

#[cfg(test)]
mod tests;

use zeroize::Zeroizing;

pub use error::{KeySourceError, StoreError, VaultError};
pub use format::{MAGIC, MAX_INDEX_LEN, METHOD_HELLO, NONCE_LEN, TAG_LEN};
pub use key::{CHALLENGE_LEN, KDF_INFO, KEY_LEN, KeySource, VaultKey, derive_vault_key};
pub use record::{AccountId, IndexEntry, Session, SessionFile};
pub use store::VaultStore;

use record::{FileOut, RecordIn, RecordOut};

/// The vault, with its key source and its store.
pub struct Vault<K: KeySource, S: VaultStore> {
    keys: K,
    store: S,
}

struct Entry {
    id: AccountId,
    name: String,
    session: Session,
}

/// A vault that is open. It holds the key and the decrypted sessions.
///
/// Drop it or call [`Vault::save`] as soon as the work is done. Both erase the
/// key and the sessions.
pub struct UnlockedVault {
    challenge: [u8; CHALLENGE_LEN],
    // The key is needed for the save with a new nonce.
    key: VaultKey,
    entries: Vec<Entry>,
}

impl std::fmt::Debug for UnlockedVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UnlockedVault(<hidden>)")
    }
}

impl UnlockedVault {
    /// The rows of the index, in the order of the rows.
    pub fn index(&self) -> Vec<IndexEntry> {
        self.entries
            .iter()
            .map(|entry| IndexEntry {
                id: entry.id,
                name: entry.name.clone(),
            })
            .collect()
    }

    /// The session of an account.
    pub fn session(&self, id: &AccountId) -> Option<&Session> {
        self.entries
            .iter()
            .find(|entry| entry.id == *id)
            .map(|entry| &entry.session)
    }

    /// Add an account at the end. Give the new identifier.
    pub fn add(&mut self, name: &str, session: Session) -> Result<AccountId, VaultError> {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| VaultError::Random)?;
        let id = AccountId::from_bytes(bytes);
        self.entries.push(Entry {
            id,
            name: name.to_owned(),
            session,
        });
        Ok(id)
    }

    /// Replace the session of an account. The old session is erased.
    pub fn replace(&mut self, id: &AccountId, session: Session) -> Result<(), VaultError> {
        self.entry_mut(id)?.session = session;
        Ok(())
    }

    /// Remove an account. Its session is erased.
    pub fn remove(&mut self, id: &AccountId) -> Result<(), VaultError> {
        let position = self
            .entries
            .iter()
            .position(|entry| entry.id == *id)
            .ok_or(VaultError::UnknownAccount)?;
        self.entries.remove(position);
        Ok(())
    }

    /// Change the name of an account.
    pub fn rename(&mut self, id: &AccountId, name: &str) -> Result<(), VaultError> {
        self.entry_mut(id)?.name = name.to_owned();
        Ok(())
    }

    fn entry_mut(&mut self, id: &AccountId) -> Result<&mut Entry, VaultError> {
        self.entries
            .iter_mut()
            .find(|entry| entry.id == *id)
            .ok_or(VaultError::UnknownAccount)
    }
}

impl<K: KeySource, S: VaultStore> Vault<K, S> {
    /// Make a vault handle. It reads and writes nothing.
    pub fn new(keys: K, store: S) -> Self {
        Self { keys, store }
    }

    /// The key source.
    pub fn keys(&self) -> &K {
        &self.keys
    }

    /// The store.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// Read the index. It needs no key and gives no gesture.
    ///
    /// The rows are not authenticated before an unlock. Do not trust them for
    /// a security decision. The unlock checks them against the records.
    pub fn read_index(&self) -> Result<Vec<IndexEntry>, VaultError> {
        let bytes = self.store.read()?.ok_or(VaultError::NoVault)?;
        let layout = format::parse(&bytes)?;
        format::decode_index(&bytes, &layout)
    }

    /// Write a new empty vault with a new random challenge. It uses one key
    /// call. It replaces an old vault file, so call it only when the old
    /// vault is lost (the key does not exist) or when the user agrees.
    pub fn create(&self) -> Result<(), VaultError> {
        let bytes = self.empty_file()?;
        self.store.write(&bytes)?;
        Ok(())
    }

    fn empty_file(&self) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let mut challenge = [0_u8; CHALLENGE_LEN];
        getrandom::fill(&mut challenge).map_err(|_| VaultError::Random)?;
        let key = self.keys.derive_key(&challenge)?;
        format::encode(&challenge, &key, &[], &[])
    }

    /// Open the vault. It uses one key call.
    ///
    /// A file with a damaged structure gives an error before the key call, so
    /// no gesture is asked for it. A cut inside the ciphertext or a changed
    /// index passes the structure check and fails at the decryption, after the
    /// gesture.
    pub fn unlock(&self) -> Result<UnlockedVault, VaultError> {
        self.unlock_file(Zeroizing::new(
            self.store.read()?.ok_or(VaultError::NoVault)?,
        ))
    }

    /// Check both gestures without writing an empty vault. Only a complete
    /// first save creates the file. The first key drops before the next prompt.
    pub(crate) fn prepare_first_save(
        &self,
        before_unlock: impl FnOnce(),
    ) -> Result<UnlockedVault, VaultError> {
        let bytes = self.empty_file()?;
        before_unlock();
        self.unlock_file(bytes)
    }

    fn unlock_file(&self, mut bytes: Zeroizing<Vec<u8>>) -> Result<UnlockedVault, VaultError> {
        // The file buffer is decrypted in place, so it holds plain text.
        let layout = format::parse(&bytes)?;
        let index = format::decode_index(&bytes, &layout)?;
        let key = self.keys.derive_key(&layout.challenge)?;
        let plain_len = format::decrypt_in_place(&mut bytes, &layout, &key)?;
        let plain = &bytes[layout.body_start..layout.body_start + plain_len];
        let (records, rest) =
            postcard::take_from_bytes::<Vec<RecordIn>>(plain).map_err(|_| VaultError::Damaged)?;
        if !rest.is_empty() || records.len() != index.len() {
            return Err(VaultError::Damaged);
        }
        let mut entries = Vec::with_capacity(index.len());
        for (row, record) in index.into_iter().zip(records) {
            let (id, session) = record.into_parts();
            // The identifiers of the index and of the records must agree.
            let duplicate = entries.iter().any(|entry: &Entry| entry.id == row.id);
            if id != row.id || duplicate {
                return Err(VaultError::Damaged);
            }
            entries.push(Entry {
                id,
                name: row.name,
                session,
            });
        }
        Ok(UnlockedVault {
            challenge: layout.challenge,
            key,
            entries,
        })
    }

    /// Write the vault with a new nonce and the same key. It uses no key
    /// call. It consumes the unlocked vault, so the key is erased.
    pub fn save(&self, unlocked: UnlockedVault) -> Result<(), VaultError> {
        let index = unlocked.index();
        // These wire values hold only references and pointers.
        let records: Vec<RecordOut<'_>> = unlocked
            .entries
            .iter()
            .map(|entry| RecordOut {
                id: &entry.id,
                puuid: &entry.session.puuid,
                files: entry
                    .session
                    .files
                    .iter()
                    .map(|file| FileOut {
                        path: &file.path,
                        bytes: file.bytes.as_slice(),
                    })
                    .collect(),
                saved_at: entry.session.saved_at,
            })
            .collect();
        let bytes = format::encode(&unlocked.challenge, &unlocked.key, &index, &records)?;
        self.store.write(&bytes)?;
        Ok(())
    }
}
