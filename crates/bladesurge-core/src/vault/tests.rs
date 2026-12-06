//! Tests of the vault. All data is synthetic.

use std::cell::{Cell, RefCell};

use super::format::{self, MAGIC, MAX_INDEX_LEN, NONCE_LEN, TAG_LEN};
use super::record::{FileOut, RecordOut};
use super::*;

const FILE_CONTENT: &[u8] = b"synthetic-session-not-a-token";
const FILE_PATH: &str = "Config/synthetic-session-file.yaml";
const PUUID: &str = "00000000-synthetic-puuid-0000";
const KEY_A: [u8; 32] = [0x11; 32];
const KEY_B: [u8; 32] = [0x22; 32];

struct FakeKeys {
    key: [u8; 32],
    calls: Cell<u32>,
    error: Cell<Option<KeySourceError>>,
}

impl FakeKeys {
    fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            calls: Cell::new(0),
            error: Cell::new(None),
        }
    }
}

impl KeySource for FakeKeys {
    fn derive_key(&self, _challenge: &[u8; 32]) -> Result<VaultKey, KeySourceError> {
        self.calls.set(self.calls.get() + 1);
        match self.error.get() {
            Some(error) => Err(error),
            None => Ok(VaultKey::new(&self.key)),
        }
    }
}

#[derive(Default)]
struct MemStore {
    data: RefCell<Option<Vec<u8>>>,
}

impl MemStore {
    fn with(bytes: Vec<u8>) -> Self {
        Self {
            data: RefCell::new(Some(bytes)),
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.data.borrow().clone().expect("the store has a file")
    }
}

impl VaultStore for MemStore {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.data.borrow().clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
        *self.data.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
}

type TestVault = Vault<FakeKeys, MemStore>;

fn session() -> Session {
    Session {
        puuid: PUUID.to_owned(),
        files: vec![SessionFile {
            path: FILE_PATH.to_owned(),
            bytes: zeroize::Zeroizing::new(FILE_CONTENT.to_vec()),
        }],
        saved_at: 1_700_000_000,
    }
}

fn new_vault() -> TestVault {
    let vault = Vault::new(FakeKeys::new(KEY_A), MemStore::default());
    vault.create().expect("create");
    vault
}

fn vault_with_account() -> (TestVault, AccountId) {
    let vault = new_vault();
    let mut open = vault.unlock().expect("unlock");
    let id = open.add("Main#EUW", session()).expect("add");
    vault.save(open).expect("save");
    (vault, id)
}

fn calls(vault: &TestVault) -> u32 {
    vault.keys().calls.get()
}

// Test 1.
#[test]
fn a_record_is_read_back() {
    let (vault, id) = vault_with_account();
    let open = vault.unlock().expect("unlock");
    let read = open.session(&id).expect("the record exists");
    assert_eq!(read.puuid, PUUID);
    assert_eq!(read.saved_at, 1_700_000_000);
    assert_eq!(read.files.len(), 1);
    assert_eq!(read.files[0].path, FILE_PATH);
    assert_eq!(read.files[0].bytes.as_slice(), FILE_CONTENT);
    assert_eq!(
        open.index(),
        vec![IndexEntry {
            id,
            name: "Main#EUW".to_owned()
        }]
    );
}

// Test 2.
#[test]
fn a_wrong_key_gives_the_decrypt_error() {
    let (vault, _) = vault_with_account();
    let other = Vault::new(FakeKeys::new(KEY_B), MemStore::with(vault.store().bytes()));
    assert_eq!(other.unlock().unwrap_err(), VaultError::Decrypt);
}

// Test 3.
#[test]
fn a_changed_byte_in_each_part_gives_its_exact_error() {
    let (vault, _) = vault_with_account();
    let original = vault.store().bytes();
    let layout = format::parse(&original).expect("layout");
    let index_start = 5 + 32 + 4;
    let name_start = original
        .windows(b"Main#EUW".len())
        .position(|window| window == b"Main#EUW")
        .expect("the name is in the index");
    assert!(name_start >= index_start && name_start < layout.index_end);
    let parts = [
        // The structure checks refuse these parts before any decryption.
        ("magic", 0, VaultError::Damaged),
        ("key method", 4, VaultError::UnsupportedMethod),
        ("index length", index_start - 4, VaultError::Damaged),
        ("count of the index rows", index_start, VaultError::Damaged),
        // The structure stays valid. Only the authentication can find these.
        ("challenge", 5, VaultError::Decrypt),
        ("text of an account name", name_start, VaultError::Decrypt),
        ("nonce", layout.index_end, VaultError::Decrypt),
        ("ciphertext", layout.body_start, VaultError::Decrypt),
        ("tag", original.len() - 1, VaultError::Decrypt),
    ];
    for (name, position, expected) in parts {
        let mut bytes = original.clone();
        bytes[position] ^= 0x01;
        let changed = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes));
        assert_eq!(
            changed.unlock().unwrap_err(),
            expected,
            "a change in the {name}"
        );
    }
}

#[test]
fn swapped_account_names_in_the_index_give_the_decrypt_error() {
    let vault = new_vault();
    let mut open = vault.unlock().expect("unlock");
    open.add("Main#EUW", session()).expect("add");
    open.add("Alt#EUW1", session()).expect("add");
    vault.save(open).expect("save");
    // The two names have the same length, so the structure stays valid.
    let first = b"Main#EUW";
    let second = b"Alt#EUW1";
    assert_eq!(first.len(), second.len());
    let mut bytes = vault.store().bytes();
    let find = |bytes: &[u8], needle: &[u8]| {
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
            .expect("the name is in the index")
    };
    let at_first = find(&bytes, first);
    let at_second = find(&bytes, second);
    bytes[at_first..at_first + first.len()].copy_from_slice(second);
    bytes[at_second..at_second + second.len()].copy_from_slice(first);
    let swapped = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes));
    // The index still reads, but it is not authenticated before an unlock.
    let index = swapped.read_index().expect("index");
    assert_eq!(index[0].name, "Alt#EUW1");
    assert_eq!(swapped.unlock().unwrap_err(), VaultError::Decrypt);
}

// Test 4.
#[test]
fn the_bytes_hide_the_session_but_show_the_name() {
    let (vault, _) = vault_with_account();
    let bytes = vault.store().bytes();
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
    assert!(!has(FILE_CONTENT));
    assert!(!has(PUUID.as_bytes()));
    assert!(!has(FILE_PATH.as_bytes()));
    assert!(has(b"Main#EUW"));
}

// Test 5.
#[test]
fn two_saves_have_different_nonces_and_ciphertexts() {
    let (vault, _) = vault_with_account();
    let first = vault.store().bytes();
    let open = vault.unlock().expect("unlock");
    vault.save(open).expect("save");
    let second = vault.store().bytes();
    let layout = format::parse(&first).expect("layout");
    assert_eq!(first.len(), second.len());
    assert_ne!(first[layout.nonce_range()], second[layout.nonce_range()]);
    assert_ne!(first[layout.body_start..], second[layout.body_start..]);
}

// Test 6.
#[test]
fn the_index_is_read_with_no_key_call() {
    let (vault, id) = vault_with_account();
    let before = calls(&vault);
    let index = vault.read_index().expect("index");
    assert_eq!(calls(&vault), before);
    assert_eq!(index.len(), 1);
    assert_eq!(index[0].id, id);
    assert_eq!(index[0].name, "Main#EUW");
}

// Test 7.
#[test]
fn each_operation_uses_one_key_call() {
    let vault = Vault::new(FakeKeys::new(KEY_A), MemStore::default());
    vault.create().expect("create");
    assert_eq!(calls(&vault), 1);

    let mut open = vault.unlock().expect("unlock");
    let id = open.add("Main#EUW", session()).expect("add");
    vault.save(open).expect("save");
    assert_eq!(calls(&vault), 2, "add");

    let mut open = vault.unlock().expect("unlock");
    open.replace(&id, session()).expect("replace");
    vault.save(open).expect("save");
    assert_eq!(calls(&vault), 3, "replace");

    let mut open = vault.unlock().expect("unlock");
    open.rename(&id, "Alt#EUW").expect("rename");
    vault.save(open).expect("save");
    assert_eq!(calls(&vault), 4, "change a name");

    let mut open = vault.unlock().expect("unlock");
    open.remove(&id).expect("remove");
    vault.save(open).expect("save");
    assert_eq!(calls(&vault), 5, "remove");
}

// Test 8.
#[test]
fn remove_and_rename_change_the_index_and_the_records_together() {
    let vault = new_vault();
    let mut open = vault.unlock().expect("unlock");
    let first = open.add("Main#EUW", session()).expect("add");
    let second = open.add("Alt#EUW", session()).expect("add");
    vault.save(open).expect("save");

    let mut open = vault.unlock().expect("unlock");
    open.rename(&second, "Smurf#EUW").expect("rename");
    vault.save(open).expect("save");
    let index = vault.read_index().expect("index");
    assert_eq!(index[1].name, "Smurf#EUW");
    // The unlock checks that the index and the records agree.
    let open = vault.unlock().expect("unlock");
    assert!(open.session(&second).is_some());

    let mut open = vault.unlock().expect("unlock");
    open.remove(&first).expect("remove");
    vault.save(open).expect("save");
    let index = vault.read_index().expect("index");
    assert_eq!(index.len(), 1);
    assert_eq!(index[0].id, second);
    let open = vault.unlock().expect("unlock");
    assert!(open.session(&first).is_none());
    assert!(open.session(&second).is_some());
}

// Test 9.
#[test]
fn a_truncated_file_gives_an_error_and_no_panic() {
    let (vault, _) = vault_with_account();
    let original = vault.store().bytes();
    let layout = format::parse(&original).expect("layout");
    let smallest_valid = layout.body_start + TAG_LEN;
    for length in 0..original.len() {
        let cut = Vault::new(
            FakeKeys::new(KEY_A),
            MemStore::with(original[..length].to_vec()),
        );
        assert!(cut.unlock().is_err(), "unlock at length {length}");
        if length < smallest_valid {
            // The structure is wrong. The index read fails, and no gesture is asked for.
            assert!(cut.read_index().is_err(), "index at length {length}");
            assert_eq!(calls(&cut), 0, "no gesture at length {length}");
        } else {
            // The structure is right. Only the decryption can find the cut.
            assert!(cut.read_index().is_ok(), "index at length {length}");
        }
    }
    // The full file still opens.
    assert!(vault.unlock().is_ok());
}

// Test 10.
#[test]
fn an_unsupported_key_method_gives_its_error() {
    let (vault, _) = vault_with_account();
    for method in [2_u8, 0, 9] {
        let mut bytes = vault.store().bytes();
        bytes[4] = method;
        let other = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes));
        assert_eq!(other.unlock().unwrap_err(), VaultError::UnsupportedMethod);
        assert_eq!(
            other.read_index().unwrap_err(),
            VaultError::UnsupportedMethod
        );
    }
}

#[test]
fn an_index_length_above_the_maximum_gives_its_error() {
    let (vault, _) = vault_with_account();
    let mut bytes = vault.store().bytes();
    let too_large = u32::try_from(MAX_INDEX_LEN + 1).expect("fits");
    bytes[37..41].copy_from_slice(&too_large.to_le_bytes());
    let other = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes.clone()));
    assert_eq!(other.unlock().unwrap_err(), VaultError::IndexTooLarge);
    assert_eq!(other.read_index().unwrap_err(), VaultError::IndexTooLarge);
    bytes[37..41].copy_from_slice(&u32::MAX.to_le_bytes());
    let other = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes));
    assert_eq!(other.read_index().unwrap_err(), VaultError::IndexTooLarge);
}

#[test]
fn a_save_with_a_too_large_index_gives_its_error() {
    let vault = new_vault();
    let mut open = vault.unlock().expect("unlock");
    open.add(&"n".repeat(MAX_INDEX_LEN), session())
        .expect("add");
    assert_eq!(vault.save(open).unwrap_err(), VaultError::IndexTooLarge);
    // The old file stays.
    assert!(vault.unlock().is_ok());
}

// Test 11.
#[test]
fn the_key_derivation_depends_on_both_inputs() {
    let challenge = [3_u8; 32];
    let same_a = derive_vault_key(b"synthetic-signature-one", &challenge);
    let same_b = derive_vault_key(b"synthetic-signature-one", &challenge);
    assert_eq!(same_a.as_bytes(), same_b.as_bytes());
    let other_signature = derive_vault_key(b"synthetic-signature-two", &challenge);
    assert_ne!(same_a.as_bytes(), other_signature.as_bytes());
    let other_challenge = derive_vault_key(b"synthetic-signature-one", &[4_u8; 32]);
    assert_ne!(same_a.as_bytes(), other_challenge.as_bytes());
}

#[test]
fn the_key_derivation_gives_the_known_key() {
    // A change of this value breaks each vault that exists. The key must
    // stay the same for the same signature and challenge.
    const EXPECTED: [u8; 32] = [
        231, 95, 210, 56, 81, 44, 247, 80, 0, 185, 178, 45, 192, 55, 170, 225, 94, 205, 141, 98,
        234, 19, 161, 23, 55, 101, 69, 39, 2, 77, 220, 179,
    ];
    let key = derive_vault_key(b"synthetic-signature-one", &[3_u8; 32]);
    assert_eq!(key.as_bytes(), &EXPECTED);
}

#[test]
fn the_hkdf_call_gives_the_rfc_5869_vector() {
    // RFC 5869, appendix A.1, test case 1.
    let ikm = [0x0b_u8; 22];
    let salt: Vec<u8> = (0x00..=0x0c).collect();
    let info: Vec<u8> = (0xf0..=0xf9).collect();
    let mut okm = [0_u8; 42];
    key::hkdf_sha256(&ikm, &salt, &info, &mut okm);
    let expected =
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865";
    let hex: String = okm.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex, expected);
}

// Test 12.
#[test]
fn no_file_is_its_own_error() {
    let vault = Vault::new(FakeKeys::new(KEY_A), MemStore::default());
    assert_eq!(vault.unlock().unwrap_err(), VaultError::NoVault);
    assert_eq!(vault.read_index().unwrap_err(), VaultError::NoVault);
    assert_eq!(calls(&vault), 0);
}

#[test]
fn each_key_source_error_is_its_own_error() {
    let (vault, _) = vault_with_account();
    let cases = [
        (KeySourceError::KeyMissing, VaultError::KeyMissing),
        (KeySourceError::Cancelled, VaultError::Cancelled),
        (KeySourceError::Unavailable, VaultError::HelloUnavailable),
        (KeySourceError::Failed(7), VaultError::KeyFailed(7)),
    ];
    for (source, expected) in cases {
        vault.keys().error.set(Some(source));
        assert_eq!(vault.unlock().unwrap_err(), expected);
        assert_eq!(vault.create().unwrap_err(), expected);
    }
}

#[test]
fn a_new_vault_replaces_a_lost_one() {
    let (vault, _) = vault_with_account();
    vault.keys().error.set(Some(KeySourceError::KeyMissing));
    assert_eq!(vault.unlock().unwrap_err(), VaultError::KeyMissing);
    vault.keys().error.set(None);
    vault.create().expect("create");
    assert!(vault.read_index().expect("index").is_empty());
}

#[test]
fn a_mismatch_of_the_index_and_the_records_gives_the_damaged_error() {
    let id = AccountId::from_bytes([1; 16]);
    let other = AccountId::from_bytes([2; 16]);
    let index = [IndexEntry {
        id: other,
        name: "Main#EUW".to_owned(),
    }];
    let records = [RecordOut {
        id: &id,
        puuid: PUUID,
        files: vec![FileOut {
            path: FILE_PATH,
            bytes: FILE_CONTENT,
        }],
        saved_at: 1,
    }];
    let key = VaultKey::new(&KEY_A);
    let bytes = format::encode(&[9; 32], &key, &index, &records).expect("encode");
    let vault = Vault::new(FakeKeys::new(KEY_A), MemStore::with(bytes.to_vec()));
    assert_eq!(vault.unlock().unwrap_err(), VaultError::Damaged);
}

#[test]
fn an_unknown_account_gives_its_error() {
    let vault = new_vault();
    let mut open = vault.unlock().expect("unlock");
    let id = AccountId::from_bytes([5; 16]);
    assert_eq!(open.remove(&id).unwrap_err(), VaultError::UnknownAccount);
    assert_eq!(
        open.rename(&id, "x").unwrap_err(),
        VaultError::UnknownAccount
    );
    assert_eq!(
        open.replace(&id, session()).unwrap_err(),
        VaultError::UnknownAccount
    );
}

#[test]
fn the_format_starts_with_the_magic_and_has_the_sizes() {
    let vault = new_vault();
    let bytes = vault.store().bytes();
    assert_eq!(bytes[..4], MAGIC);
    assert_eq!(bytes[4], METHOD_HELLO);
    // An empty vault: the index is one byte (the zero count) and so is the list.
    assert_eq!(bytes.len(), 41 + 1 + NONCE_LEN + 1 + TAG_LEN);
}

#[test]
fn debug_output_hides_the_secrets() {
    let text = format!("{:?} {:?}", session(), VaultKey::new(&KEY_A));
    assert!(!text.contains(PUUID));
    assert!(!text.contains("synthetic"));
    assert!(!text.contains("17"));
    let (vault, _) = vault_with_account();
    let open = vault.unlock().expect("unlock");
    assert_eq!(format!("{open:?}"), "UnlockedVault(<hidden>)");
}
