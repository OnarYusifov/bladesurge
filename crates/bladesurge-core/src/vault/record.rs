//! The types of the accounts, the sessions and their wire form.
//!
//! The public secret types have no `Serialize`. Only the private wire types
//! in this file have it, so no code can write a session outside the vault.

use std::fmt;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// The random identifier of an account. It is not a Riot identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccountId([u8; 16]);

impl AccountId {
    /// Make an identifier from 16 bytes.
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Give the 16 bytes of the identifier.
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// One row of the index. The index is in plain text in the vault file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    /// The identifier of the account.
    pub id: AccountId,
    /// The name that the user gave to the account.
    pub name: String,
}

/// One saved file of a session.
///
/// The bytes are in a `Zeroizing` vector, and the drop erases them.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SessionFile {
    /// The path of the file.
    pub path: String,
    /// The content of the file.
    pub bytes: Zeroizing<Vec<u8>>,
}

/// The saved session of one account.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Session {
    /// The identifier of the Riot account (a PUUID).
    pub puuid: String,
    /// The saved files.
    pub files: Vec<SessionFile>,
    /// The time of the save, in seconds since the Unix epoch.
    #[zeroize(skip)]
    pub saved_at: u64,
}

// The `Debug` of a secret type prints only a placeholder.
impl fmt::Debug for SessionFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionFile(<hidden>)")
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(<hidden>)")
    }
}

// The wire types. The encoding of a record is: the identifier (16 bytes), the
// PUUID, the list of files (path, bytes) and the time of the save.

#[derive(Serialize)]
pub(crate) struct FileOut<'a> {
    pub path: &'a str,
    #[serde(serialize_with = "serialize_bytes")]
    pub bytes: &'a [u8],
}

#[derive(Serialize)]
pub(crate) struct RecordOut<'a> {
    pub id: &'a AccountId,
    pub puuid: &'a str,
    pub files: Vec<FileOut<'a>>,
    pub saved_at: u64,
}

/// The strings are `Zeroizing`, so each error path of the decoding also
/// erases them.
#[derive(Deserialize)]
pub(crate) struct FileIn {
    #[serde(deserialize_with = "deserialize_string")]
    pub path: Zeroizing<String>,
    #[serde(deserialize_with = "deserialize_bytes")]
    pub bytes: Zeroizing<Vec<u8>>,
}

#[derive(Deserialize)]
pub(crate) struct RecordIn {
    pub id: AccountId,
    #[serde(deserialize_with = "deserialize_string")]
    pub puuid: Zeroizing<String>,
    pub files: Vec<FileIn>,
    pub saved_at: u64,
}

impl RecordIn {
    /// Move the data into a session. A move copies only pointers.
    pub(crate) fn into_parts(self) -> (AccountId, Session) {
        let files = self
            .files
            .into_iter()
            .map(|mut file| SessionFile {
                path: std::mem::take(&mut *file.path),
                bytes: file.bytes,
            })
            .collect();
        let mut puuid = self.puuid;
        (
            self.id,
            Session {
                puuid: std::mem::take(&mut *puuid),
                files,
                saved_at: self.saved_at,
            },
        )
    }
}

fn serialize_bytes<S: Serializer>(bytes: &&[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_bytes(bytes)
}

/// Read a byte string into a vector of the exact size.
/// A vector that grows by reallocation leaves old copies in memory.
fn deserialize_bytes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Zeroizing<Vec<u8>>, D::Error> {
    struct BytesVisitor;

    impl Visitor<'_> for BytesVisitor {
        type Value = Zeroizing<Vec<u8>>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a byte string")
        }

        fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
            let mut vector = Vec::with_capacity(bytes.len());
            vector.extend_from_slice(bytes);
            Ok(Zeroizing::new(vector))
        }
    }

    deserializer.deserialize_bytes(BytesVisitor)
}

/// Read a string into a `Zeroizing` string of the exact size.
/// The drop of the value erases it, also on an error path.
fn deserialize_string<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Zeroizing<String>, D::Error> {
    struct StringVisitor;

    impl Visitor<'_> for StringVisitor {
        type Value = Zeroizing<String>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a string")
        }

        fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
            let mut string = String::with_capacity(text.len());
            string.push_str(text);
            Ok(Zeroizing::new(string))
        }
    }

    deserializer.deserialize_str(StringVisitor)
}
