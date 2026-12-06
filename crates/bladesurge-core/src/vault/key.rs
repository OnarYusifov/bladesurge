//! The vault key, the key source trait and the key derivation.

use std::fmt;

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroize;

use super::error::KeySourceError;

/// The size of the vault key in bytes.
pub const KEY_LEN: usize = 32;
/// The size of the challenge in bytes.
pub const CHALLENGE_LEN: usize = 32;
/// The info text of the key derivation. It names the use and the version.
pub const KDF_INFO: &[u8] = b"Bladesurge vault key v1";

/// The 32-byte vault key.
///
/// The bytes are on the heap in a box. A move of the key then
/// moves only a pointer, so no copy stays on the stack. The drop writes zeros
/// over the bytes. The type has no `Clone`, no `Serialize` and a `Debug` that
/// shows no byte.
pub struct VaultKey(Box<[u8; KEY_LEN]>);

impl Drop for VaultKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl VaultKey {
    /// Copy the key from a borrowed array. The caller erases its own copy.
    pub fn new(bytes: &[u8; KEY_LEN]) -> Self {
        Self(Box::new(*bytes))
    }

    pub(crate) fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for VaultKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VaultKey(<hidden>)")
    }
}

/// The source of the vault key.
///
/// In the real app one call is one Windows Hello gesture. The key source
/// signs the challenge and calls [`derive_vault_key`].
pub trait KeySource {
    /// Give the vault key for a challenge.
    fn derive_key(&self, challenge: &[u8; CHALLENGE_LEN]) -> Result<VaultKey, KeySourceError>;
}

/// Derive the vault key from a signature and the challenge of the vault.
///
/// It uses HKDF-SHA256. The input key is the signature. The salt is the
/// challenge. The info text is [`KDF_INFO`].
pub fn derive_vault_key(signature: &[u8], challenge: &[u8; CHALLENGE_LEN]) -> VaultKey {
    let mut key = VaultKey(Box::new([0_u8; KEY_LEN]));
    hkdf_sha256(signature, challenge, KDF_INFO, key.0.as_mut_slice());
    key
}

/// The call of the HKDF package. The output length is the length of `okm`.
///
/// The output length is at most 255 times 32 bytes. All callers use 32 bytes.
pub(crate) fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], okm: &mut [u8]) {
    let hkdf = Hkdf::<Sha256>::new(Some(salt), ikm);
    hkdf.expand(info, okm)
        .expect("the output length is smaller than 255 times the hash size");
}
