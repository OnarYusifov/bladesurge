//! The vault store trait.

use super::error::StoreError;

/// The place where the vault file is kept.
///
/// The real store (in the app crate) writes a temporary file, then renames it
/// over the vault. A crash then does not damage the vault.
pub trait VaultStore {
    /// Read the full vault file. Give `None` if the file does not exist.
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError>;

    /// Write the full vault file.
    fn write(&self, bytes: &[u8]) -> Result<(), StoreError>;
}
