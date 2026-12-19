//! The Windows Hello key source of the vault.
//!
//! It is the real code behind the `KeySource` trait of the core. One call of
//! `derive_key` is one Windows Hello gesture: the app signs the challenge of
//! the vault with a key credential, and the core derives the vault key from
//! the signature. The design is in `docs/vault.md`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bladesurge_core::vault::{
    CHALLENGE_LEN, KeySource, KeySourceError, VaultKey, derive_vault_key,
};
use windows::Security::Credentials::{
    KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::IBuffer;
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
use windows::core::{HSTRING, Interface, w};
use zeroize::Zeroize;

/// How often the helper looks for the prompt window.
const PROMPT_POLL: Duration = Duration::from_millis(100);
/// How many times the helper looks for the prompt window.
const PROMPT_POLL_COUNT: u32 = 40;

/// What to do when the Windows Hello key does not exist.
///
/// Use `OpenOnly` for each unlock of a vault that exists. Use
/// `CreateIfMissing` only for a new vault. If the key is lost (for example
/// after a reset of Windows Hello), `CreateIfMissing` makes a new key with no
/// notice. The new key cannot open the old vault, so the unlock gives
/// `Decrypt` and not `KeyMissing`. `OpenOnly` gives `KeyMissing`, and the app
/// can then tell the user that the vault key is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMode {
    /// A missing key gives `KeySourceError::KeyMissing`. Use it to unlock a
    /// vault that exists.
    OpenOnly,
    /// Make the key if it does not exist. Use it only for a new vault.
    CreateIfMissing,
}

/// The key source that uses a Windows Hello key credential.
///
/// `derive_key` blocks the calling thread until the user answers the prompt.
/// The UI must call it from a background thread, not from the UI thread
/// (this comes with issue #10). The type is `Send` and `Sync`.
///
/// The mode is fixed when the source is made. Do not use one
/// `CreateIfMissing` source for both `create()` and `unlock()`. Make a
/// `CreateIfMissing` source for `create()` of a new vault, and an `OpenOnly`
/// source for each `unlock()`. See [`KeyMode`] for the reason.
#[derive(Clone, Debug)]
pub struct HelloKeySource {
    key_name: String,
    mode: KeyMode,
}

impl HelloKeySource {
    /// Make a key source for the key credential with this name.
    pub fn new(key_name: &str, mode: KeyMode) -> Self {
        Self {
            key_name: key_name.to_owned(),
            mode,
        }
    }

    /// Find out if the key credential exists. This shows no prompt.
    #[allow(dead_code)] // The tray code uses it from issue #10.
    pub fn key_exists(&self) -> Result<bool, KeySourceError> {
        ensure_supported()?;
        let opened = KeyCredentialManager::OpenAsync(&HSTRING::from(&self.key_name))
            .and_then(|operation| operation.join())
            .map_err(failed)?;
        let status = opened.Status().map_err(failed)?;
        Ok(status == KeyCredentialStatus::Success)
    }

    /// Open the key credential. Make it when the mode allows it.
    fn open_credential(&self) -> Result<KeyCredential, KeySourceError> {
        let name = HSTRING::from(&self.key_name);
        let opened = KeyCredentialManager::OpenAsync(&name)
            .and_then(|operation| operation.join())
            .map_err(failed)?;
        let status = opened.Status().map_err(failed)?;
        if status == KeyCredentialStatus::Success {
            return opened.Credential().map_err(failed);
        }
        if status != KeyCredentialStatus::NotFound || self.mode == KeyMode::OpenOnly {
            return Err(map_status(status).unwrap_err());
        }

        // The key does not exist. Windows Hello asks for a gesture to make it.
        let front = PromptFront::start();
        let created = KeyCredentialManager::RequestCreateAsync(
            &name,
            KeyCredentialCreationOption::FailIfExists,
        )
        .and_then(|operation| operation.join());
        drop(front);
        let created = created.map_err(failed)?;
        map_status(created.Status().map_err(failed)?)?;
        created.Credential().map_err(failed)
    }
}

impl KeySource for HelloKeySource {
    /// Give the vault key for a challenge. It blocks until the user answers
    /// the Windows Hello prompt, so do not call it on the UI thread.
    fn derive_key(&self, challenge: &[u8; CHALLENGE_LEN]) -> Result<VaultKey, KeySourceError> {
        ensure_supported()?;
        let credential = self.open_credential()?;
        // The challenge is not secret. The vault file holds it in plain text.
        let challenge_buffer =
            CryptographicBuffer::CreateFromByteArray(challenge).map_err(failed)?;

        let front = PromptFront::start();
        let signed = credential
            .RequestSignAsync(&challenge_buffer)
            .and_then(|operation| operation.join());
        drop(front);
        let signed = signed.map_err(failed)?;
        map_status(signed.Status().map_err(failed)?)?;

        // Windows Hello gives the signature in a buffer that the credential
        // result owns. The key derivation reads it in place. Then the zeros
        // go over the buffer.
        let signature = signed.Result().map_err(failed)?;
        with_buffer_bytes(&signature, |bytes| derive_vault_key(bytes, challenge))
    }
}

/// Map the status of a key credential call to a result. It is a pure function.
///
/// No error holds a signature or a key. `Failed` holds the number of the status.
pub fn map_status(status: KeyCredentialStatus) -> Result<(), KeySourceError> {
    match status {
        KeyCredentialStatus::Success => Ok(()),
        KeyCredentialStatus::UserCanceled => Err(KeySourceError::Cancelled),
        KeyCredentialStatus::NotFound => Err(KeySourceError::KeyMissing),
        other => Err(KeySourceError::Failed(other.0)),
    }
}

/// Map a Windows error to a key source error. It keeps only the code.
fn failed(error: windows::core::Error) -> KeySourceError {
    KeySourceError::Failed(error.code().0)
}

pub fn ensure_supported() -> Result<(), KeySourceError> {
    let supported = KeyCredentialManager::IsSupportedAsync()
        .and_then(|operation| operation.join())
        .map_err(failed)?;
    if supported {
        Ok(())
    } else {
        Err(KeySourceError::Unavailable)
    }
}

/// Give the bytes of a WinRT buffer to `use_bytes` without a copy. Then write
/// zeros over the buffer, also when `use_bytes` returns a value.
fn with_buffer_bytes<T>(
    buffer: &IBuffer,
    use_bytes: impl FnOnce(&[u8]) -> T,
) -> Result<T, KeySourceError> {
    let length = buffer.Length().map_err(failed)? as usize;
    let access: IBufferByteAccess = buffer.cast().map_err(failed)?;
    // SAFETY: `Buffer` gives a pointer to the bytes that the buffer owns.
    // The call has no other precondition.
    let pointer = unsafe { access.Buffer() }.map_err(failed)?;
    if pointer.is_null() || length == 0 {
        return Err(KeySourceError::Failed(0));
    }
    // SAFETY: The pointer is not null and points to `length` bytes of the
    // buffer. The buffer is alive for the time of this function, because the
    // caller holds a reference. No other reference to these bytes exists on
    // this thread, and the WinRT code does not use the buffer now.
    let bytes = unsafe { std::slice::from_raw_parts_mut(pointer, length) };
    let value = use_bytes(bytes);
    // `zeroize` writes the zeros in a way that the compiler cannot remove.
    bytes.zeroize();
    Ok(value)
}

/// A helper thread that brings the Windows Hello prompt to the front.
///
/// A Win32 app can get the prompt behind its windows. Chromium has the same
/// problem and uses the same work-around: find the window of the class
/// `Credential Dialog Xaml Host` and give it the focus. This changes only the
/// focus. It sends no input. The drop stops and joins the thread.
struct PromptFront {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PromptFront {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            for _ in 0..PROMPT_POLL_COUNT {
                thread::sleep(PROMPT_POLL);
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                // SAFETY: FindWindowW reads a constant class name and no
                // window name. The call has no other precondition.
                let window = unsafe { FindWindowW(w!("Credential Dialog Xaml Host"), None) };
                if let Ok(window) = window
                    && !window.is_invalid()
                {
                    // SAFETY: The handle comes from FindWindowW. A stale
                    // handle only makes the call fail. The call changes only
                    // the focus.
                    let _ = unsafe { SetForegroundWindow(window) };
                    return;
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for PromptFront {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_gives_ok() {
        assert_eq!(map_status(KeyCredentialStatus::Success), Ok(()));
    }

    #[test]
    fn cancel_by_the_user_gives_cancelled() {
        assert_eq!(
            map_status(KeyCredentialStatus::UserCanceled),
            Err(KeySourceError::Cancelled)
        );
    }

    #[test]
    fn not_found_gives_key_missing() {
        assert_eq!(
            map_status(KeyCredentialStatus::NotFound),
            Err(KeySourceError::KeyMissing)
        );
    }

    #[test]
    fn each_other_failure_gives_failed_with_the_code() {
        for status in [
            KeyCredentialStatus::UnknownError,
            KeyCredentialStatus::UserPrefersPassword,
            KeyCredentialStatus::CredentialAlreadyExists,
            KeyCredentialStatus::SecurityDeviceLocked,
            KeyCredentialStatus(99),
        ] {
            assert_eq!(map_status(status), Err(KeySourceError::Failed(status.0)));
        }
    }

    #[test]
    fn key_source_can_move_to_another_thread() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<HelloKeySource>();
    }

    #[test]
    fn the_buffer_is_zero_after_the_use() {
        // A synthetic buffer. This test shows no prompt and uses no key.
        let buffer = CryptographicBuffer::CreateFromByteArray(&[0xAB_u8; 16]).expect("buffer");
        let seen = with_buffer_bytes(&buffer, |bytes| bytes.to_vec()).expect("first use");
        assert_eq!(seen, vec![0xAB_u8; 16]);
        let after = with_buffer_bytes(&buffer, |bytes| bytes.to_vec()).expect("second use");
        assert_eq!(after, vec![0_u8; 16]);
    }
}
