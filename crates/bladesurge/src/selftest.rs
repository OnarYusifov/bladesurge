//! The vault self-test for Onar: `cargo run -p bladesurge -- --vault-selftest`.
//!
//! It uses the real Windows Hello key `Bladesurge` and a test file in the temp
//! folder of the system. It never uses the real vault file. It writes only
//! synthetic data. The output shows only in the debug program, because the
//! release program has no console.

use std::path::PathBuf;

use bladesurge_core::vault::{AccountId, Session, SessionFile, Vault, VaultError};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use crate::config;
use crate::hello::{HelloKeySource, KeyMode};
use crate::vault_file::FileVaultStore;

const ACCOUNT_NAME: &str = "Main#EUW";
const PUUID: &str = "00000000-0000-4000-8000-000000000000";
const FILE_PATH: &str = "synthetic/session.txt";
const FILE_CONTENT: &[u8] = b"synthetic-session-not-a-token";
const SAVED_AT: u64 = 1_700_000_000;

/// The step that failed and the case of the error. It holds no secret.
struct Failure {
    step: &'static str,
    case: String,
}

fn fail(step: &'static str, error: VaultError) -> Failure {
    // The debug text of `VaultError` shows only the case and an error code.
    Failure {
        step,
        case: format!("{error:?}"),
    }
}

fn mismatch(step: &'static str) -> Failure {
    Failure {
        step,
        case: "the data is not equal".to_owned(),
    }
}

/// Tells Onar that a Windows Hello prompt comes.
struct Prompts {
    next: u32,
    total: u32,
}

impl Prompts {
    fn announce(&mut self, text: &str) {
        println!(
            "Windows Hello prompt {} of {} comes now. {text}",
            self.next, self.total
        );
        self.next += 1;
    }
}

fn synthetic_session() -> Session {
    Session {
        puuid: PUUID.to_owned(),
        files: vec![SessionFile {
            path: FILE_PATH.to_owned(),
            bytes: FILE_CONTENT.to_vec().into(),
        }],
        saved_at: SAVED_AT,
    }
}

fn session_matches(session: &Session) -> bool {
    let [file] = session.files.as_slice() else {
        return false;
    };
    session.puuid == PUUID
        && session.saved_at == SAVED_AT
        && file.path == FILE_PATH
        && file.bytes.as_slice() == FILE_CONTENT
}

fn steps(
    vault: &Vault<HelloKeySource, FileVaultStore>,
    prompts: &mut Prompts,
    key_exists: bool,
) -> Result<(), Failure> {
    // Step a: make a new empty vault.
    let step = "a: make a new vault";
    println!("Step {step}");
    if key_exists {
        prompts.announce("Use your gesture to sign.");
    } else {
        prompts.announce("Use your gesture to make the key.");
        prompts.announce("Use your gesture to sign.");
    }
    vault.create().map_err(|error| fail(step, error))?;

    // Step b: unlock, add one session, save.
    let step = "b: unlock, add a session and save";
    println!("Step {step}");
    prompts.announce("Use your gesture to unlock the new vault.");
    let mut unlocked = vault.unlock().map_err(|error| fail(step, error))?;
    let id: AccountId = unlocked
        .add(ACCOUNT_NAME, synthetic_session())
        .map_err(|error| fail(step, error))?;
    vault.save(unlocked).map_err(|error| fail(step, error))?;

    // Step c: read the index. This needs no unlock and shows no prompt.
    let step = "c: read the index with no unlock";
    println!("Step {step} (no prompt)");
    let index = vault.read_index().map_err(|error| fail(step, error))?;
    match index.as_slice() {
        [row] if row.id == id && row.name == ACCOUNT_NAME => {}
        _ => return Err(mismatch(step)),
    }

    // Step d: unlock again and compare the session with the original.
    let step = "d: unlock again and compare the session";
    println!("Step {step}");
    prompts.announce("Use your gesture to unlock the vault again.");
    let unlocked = vault.unlock().map_err(|error| fail(step, error))?;
    match unlocked.session(&id) {
        Some(session) if session_matches(session) => Ok(()),
        _ => Err(mismatch(step)),
    }
}

fn test_file_path() -> PathBuf {
    std::env::temp_dir().join(config::SELFTEST_FILE_NAME)
}

/// Run the self-test. Give the exit code of the program: 0 for PASS, 1 for FAIL.
pub fn run() -> i32 {
    // SAFETY: RoInitialize starts the Windows Runtime for this thread. It
    // runs before any other Windows Runtime call and before GPUI starts.
    // An error means that the thread has a mode already, which is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

    let path = test_file_path();
    let _ = std::fs::remove_file(&path);
    println!("Vault self-test. The test file is in the temp folder. It is not the real vault.");

    // The self-test makes its vault new in this run, so one source that can
    // make the key is correct here. Do not copy this for a vault that exists:
    // an unlock of such a vault must use `KeyMode::OpenOnly`.
    let keys = HelloKeySource::new(config::HELLO_KEY_NAME, KeyMode::CreateIfMissing);
    let outcome = match keys.key_exists() {
        Err(error) => Err(Failure {
            step: "0: check the Windows Hello key",
            case: format!("{error:?}"),
        }),
        Ok(key_exists) => {
            let total = if key_exists { 3 } else { 4 };
            println!("The key {} exists: {key_exists}.", config::HELLO_KEY_NAME);
            println!("Windows Hello asks for your gesture {total} times. Answer each prompt.");
            let vault = Vault::new(keys, FileVaultStore::new(path.clone()));
            let mut prompts = Prompts { next: 1, total };
            steps(&vault, &mut prompts, key_exists)
        }
    };

    // Step e: delete the test file, also after a failure.
    let _ = std::fs::remove_file(&path);
    let mut temp = path.into_os_string();
    temp.push(".tmp");
    let _ = std::fs::remove_file(PathBuf::from(temp));
    println!("Step e: the test file is deleted.");

    match outcome {
        Ok(()) => {
            println!("PASS");
            0
        }
        Err(failure) => {
            println!("FAIL at step {}: {}", failure.step, failure.case);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_session_matches_itself() {
        assert!(session_matches(&synthetic_session()));
    }

    #[test]
    fn changed_session_does_not_match() {
        let mut session = synthetic_session();
        session.puuid.push('x');
        assert!(!session_matches(&session));
    }

    #[test]
    fn test_file_is_in_the_temp_folder() {
        let path = test_file_path();
        assert_eq!(path.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(path.file_name().unwrap(), config::SELFTEST_FILE_NAME);
    }
}
