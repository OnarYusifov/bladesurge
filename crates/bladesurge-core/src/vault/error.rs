//! The errors of the vault.
//!
//! No error holds a key, a session byte or a PUUID. The texts give no detail
//! on why a decryption failed.

use std::fmt;

/// The reason why the key source gave no key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySourceError {
    /// The user cancelled the Windows Hello prompt.
    Cancelled,
    /// The key does not exist. Windows Hello was reset.
    KeyMissing,
    /// Windows Hello is not available on this PC.
    Unavailable,
    /// Another failure. The number is a code for the log, or 0.
    Failed(i32),
}

/// The reason why the store failed to read or write the vault file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreError {
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

/// The errors of the vault functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultError {
    /// The store holds no vault file.
    NoVault,
    /// The user cancelled the unlock.
    Cancelled,
    /// The key does not exist. The app can offer a new vault.
    KeyMissing,
    /// Windows Hello is not available.
    HelloUnavailable,
    /// The key source failed. The number is a code for the log, or 0.
    KeyFailed(i32),
    /// The store failed.
    Store(StoreError),
    /// The key is wrong or the file was changed. This gives no detail.
    Decrypt,
    /// The file has a wrong structure.
    Damaged,
    /// The key method of the file is not supported.
    UnsupportedMethod,
    /// The index is larger than the maximum size.
    IndexTooLarge,
    /// The random source failed.
    Random,
    /// The vault has no account with this identifier.
    UnknownAccount,
}

impl From<KeySourceError> for VaultError {
    fn from(error: KeySourceError) -> Self {
        match error {
            KeySourceError::Cancelled => Self::Cancelled,
            KeySourceError::KeyMissing => Self::KeyMissing,
            KeySourceError::Unavailable => Self::HelloUnavailable,
            KeySourceError::Failed(code) => Self::KeyFailed(code),
        }
    }
}

impl From<StoreError> for VaultError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::NoVault => "The vault file does not exist.",
            Self::Cancelled => "The unlock was cancelled.",
            Self::KeyMissing => "The vault key does not exist.",
            Self::HelloUnavailable => "Windows Hello is not available.",
            Self::KeyFailed(_) => "Windows Hello failed.",
            Self::Store(_) => "The vault file cannot be read or written.",
            Self::Decrypt => "The vault cannot be opened.",
            Self::Damaged => "The vault file is damaged.",
            Self::UnsupportedMethod => "The vault key method is not supported.",
            Self::IndexTooLarge => "The vault index is too large.",
            Self::Random => "The random source failed.",
            Self::UnknownAccount => "The vault has no such account.",
        };
        f.write_str(text)
    }
}

impl std::error::Error for VaultError {}
