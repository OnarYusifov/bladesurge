//! The vault file format, version 1.
//!
//! | Field | Size |
//! |---|---|
//! | Magic `BSV1` | 4 bytes |
//! | Key method (1 = Windows Hello) | 1 byte |
//! | Challenge | 32 bytes |
//! | Index length, little-endian | 4 bytes |
//! | Index (postcard, plain text) | the index length |
//! | Nonce | 12 bytes |
//! | Ciphertext and tag | the rest |
//!
//! The associated data is all bytes before the nonce.

use aes_gcm::aead::{Nonce, Tag};
use aes_gcm::{AeadInOut, Aes256Gcm, KeyInit};
use zeroize::Zeroizing;

use super::error::VaultError;
use super::key::{CHALLENGE_LEN, VaultKey};
use super::record::{IndexEntry, RecordOut};

/// The magic bytes at the start of the file.
pub const MAGIC: [u8; 4] = *b"BSV1";
/// The key method for Windows Hello.
pub const METHOD_HELLO: u8 = 1;
/// The maximum size of the index in bytes.
pub const MAX_INDEX_LEN: usize = 64 * 1024;
/// The size of the nonce in bytes.
pub const NONCE_LEN: usize = 12;
/// The size of the tag in bytes.
pub const TAG_LEN: usize = 16;

const INDEX_START: usize = 4 + 1 + CHALLENGE_LEN + 4;

/// The positions of the parts of a vault file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub challenge: [u8; CHALLENGE_LEN],
    /// The end of the index. Also the end of the associated data.
    pub index_end: usize,
    /// The start of the ciphertext.
    pub body_start: usize,
}

impl Layout {
    pub fn nonce_range(&self) -> std::ops::Range<usize> {
        self.index_end..self.body_start
    }
}

/// Check the structure of a file. It does not need a key.
pub(crate) fn parse(bytes: &[u8]) -> Result<Layout, VaultError> {
    if bytes.get(..4) != Some(&MAGIC[..]) {
        return Err(VaultError::Damaged);
    }
    let method = *bytes.get(4).ok_or(VaultError::Damaged)?;
    if method != METHOD_HELLO {
        return Err(VaultError::UnsupportedMethod);
    }
    let challenge: [u8; CHALLENGE_LEN] = bytes
        .get(5..5 + CHALLENGE_LEN)
        .and_then(|part| part.try_into().ok())
        .ok_or(VaultError::Damaged)?;
    let length_bytes: [u8; 4] = bytes
        .get(INDEX_START - 4..INDEX_START)
        .and_then(|part| part.try_into().ok())
        .ok_or(VaultError::Damaged)?;
    let index_len =
        usize::try_from(u32::from_le_bytes(length_bytes)).map_err(|_| VaultError::IndexTooLarge)?;
    // The check is before any allocation or slice.
    if index_len > MAX_INDEX_LEN {
        return Err(VaultError::IndexTooLarge);
    }
    let index_end = INDEX_START + index_len;
    let body_start = index_end + NONCE_LEN;
    // The file must hold the nonce and at least the tag.
    if bytes.len() < body_start + TAG_LEN {
        return Err(VaultError::Damaged);
    }
    Ok(Layout {
        challenge,
        index_end,
        body_start,
    })
}

/// Read the index of a file with a valid structure.
pub(crate) fn decode_index(bytes: &[u8], layout: &Layout) -> Result<Vec<IndexEntry>, VaultError> {
    let index_bytes = &bytes[INDEX_START..layout.index_end];
    let (index, rest) = postcard::take_from_bytes::<Vec<IndexEntry>>(index_bytes)
        .map_err(|_| VaultError::Damaged)?;
    if !rest.is_empty() {
        return Err(VaultError::Damaged);
    }
    Ok(index)
}

fn make_cipher(key: &VaultKey) -> Aes256Gcm {
    // The cipher holds the key schedule. The `zeroize` feature of `aes-gcm`
    // erases it on drop.
    Aes256Gcm::new(key.as_bytes().into())
}

/// Make the bytes of a vault file.
///
/// The buffer has its full size from the start, so it never grows by
/// reallocation. The plain text is encoded in the buffer and encrypted in
/// place. The buffer is `Zeroizing`, so an error path erases the plain text.
pub(crate) fn encode(
    challenge: &[u8; CHALLENGE_LEN],
    key: &VaultKey,
    index: &[IndexEntry],
    records: &[RecordOut<'_>],
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let index_len =
        postcard::experimental::serialized_size(index).map_err(|_| VaultError::Damaged)?;
    if index_len > MAX_INDEX_LEN {
        return Err(VaultError::IndexTooLarge);
    }
    let plain_len =
        postcard::experimental::serialized_size(records).map_err(|_| VaultError::Damaged)?;
    let index_end = INDEX_START + index_len;
    let body_start = index_end + NONCE_LEN;
    let total = body_start + plain_len + TAG_LEN;

    let mut out = Zeroizing::new(vec![0_u8; total]);
    out[..4].copy_from_slice(&MAGIC);
    out[4] = METHOD_HELLO;
    out[5..5 + CHALLENGE_LEN].copy_from_slice(challenge);
    let index_len_u32 = u32::try_from(index_len).map_err(|_| VaultError::IndexTooLarge)?;
    out[INDEX_START - 4..INDEX_START].copy_from_slice(&index_len_u32.to_le_bytes());
    let written = postcard::to_slice(index, &mut out[INDEX_START..index_end])
        .map_err(|_| VaultError::Damaged)?
        .len();
    if written != index_len {
        return Err(VaultError::Damaged);
    }

    // A new random nonce for each write.
    let mut nonce_bytes = [0_u8; NONCE_LEN];
    getrandom::fill(&mut nonce_bytes).map_err(|_| VaultError::Random)?;
    out[index_end..body_start].copy_from_slice(&nonce_bytes);

    let (head, tail) = out.split_at_mut(body_start);
    let (plain, tag_out) = tail.split_at_mut(plain_len);
    let written = postcard::to_slice(records, plain)
        .map_err(|_| VaultError::Damaged)?
        .len();
    if written != plain_len {
        return Err(VaultError::Damaged);
    }
    let nonce = Nonce::<Aes256Gcm>::from(nonce_bytes);
    let cipher = make_cipher(key);
    let tag = cipher
        .encrypt_inout_detached(&nonce, &head[..index_end], plain.into())
        .map_err(|_| VaultError::Decrypt)?;
    tag_out.copy_from_slice(&tag);
    Ok(out)
}

/// Decrypt the body of a file in place. Give the length of the plain text.
/// The plain text is then at `bytes[layout.body_start..][..length]`.
///
/// A wrong key and a changed file give the same error.
pub(crate) fn decrypt_in_place(
    bytes: &mut [u8],
    layout: &Layout,
    key: &VaultKey,
) -> Result<usize, VaultError> {
    let nonce = Nonce::<Aes256Gcm>::try_from(&bytes[layout.nonce_range()])
        .map_err(|_| VaultError::Damaged)?;
    let (head, body) = bytes.split_at_mut(layout.body_start);
    let cipher_len = body.len() - TAG_LEN;
    let (ciphertext, tag_bytes) = body.split_at_mut(cipher_len);
    let tag = Tag::<Aes256Gcm>::try_from(&*tag_bytes).map_err(|_| VaultError::Damaged)?;
    make_cipher(key)
        .decrypt_inout_detached(&nonce, &head[..layout.index_end], ciphertext.into(), &tag)
        .map_err(|_| VaultError::Decrypt)?;
    Ok(cipher_len)
}
