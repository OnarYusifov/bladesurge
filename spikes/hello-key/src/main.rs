//! Spike for issue #5: a vault key that only a Windows Hello gesture releases.
//!
//! The program makes or opens a Windows Hello key credential, asks for a
//! gesture, signs a fixed synthetic challenge, and derives a 32-byte key from
//! the signature with HKDF-SHA256. It prints only a short fingerprint of the
//! derived key. It never prints the key or the signature.
//!
//! Commands:
//!   hello-key check    Shows the facts that need no gesture. No prompt.
//!   hello-key run      Makes or opens the key, asks for a gesture, prints the fingerprint.
//!   hello-key delete   Deletes the spike key credential. No prompt.
//!
//! The spike uses only synthetic data. It does not read a Riot file.

use std::thread;
use std::time::Duration;

use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use windows::Foundation::Metadata::ApiInformation;
use windows::Security::Credentials::{
    KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
};
use windows::Security::Cryptography::Core::CryptographicPublicKeyBlobType;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::IBuffer;
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
    BCRYPT_PAD_PKCS1, BCRYPT_PAD_PSS, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_PSS_PADDING_INFO,
    BCRYPT_RSA_ALGORITHM, BCRYPT_RSAPUBLIC_BLOB, BCRYPT_SHA256_ALGORITHM,
    BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptImportKeyPair,
    BCryptOpenAlgorithmProvider, BCryptVerifySignature,
};
use windows::Win32::System::WinRT::{IBufferByteAccess, RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
use windows::core::{HSTRING, Interface, w};
use zeroize::Zeroize;

/// The name of the spike key credential. The real app uses its own name.
const KEY_NAME: &str = "bladesurge-spike-hello-key";

/// A fixed synthetic challenge. The real vault stores a random challenge in
/// the vault header.
const CHALLENGE: &[u8] = b"bladesurge spike challenge v1 (synthetic data)";

/// HKDF salt and info. They bind the derived key to this use.
const HKDF_SALT: &[u8] = b"bladesurge/vault/hello-key/salt/v1";
const HKDF_INFO: &[u8] = b"bladesurge/vault/hello-key/aes-256-gcm/v1";

/// A label for the fingerprint, so that the fingerprint is not the SHA-256 of the key.
const FINGERPRINT_LABEL: &[u8] = b"bladesurge/spike/fingerprint/v1";

fn main() {
    let command = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "check".to_string());

    // SAFETY: RoInitialize initializes the Windows Runtime for this thread.
    if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        eprintln!("RoInitialize failed: {error}");
        std::process::exit(2);
    }

    let result = match command.as_str() {
        "check" => check(),
        "run" => run(),
        "delete" => delete(),
        other => {
            eprintln!("Unknown command: {other}. Use check, run or delete.");
            std::process::exit(2);
        }
    };

    if let Err(error) = result {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}

/// Shows the facts that need no gesture.
fn check() -> windows::core::Result<()> {
    let supported = KeyCredentialManager::IsSupportedAsync()?.join()?;
    println!("Windows Hello key credential supported: {supported}");

    let contract = HSTRING::from("Windows.Foundation.UniversalApiContract");
    for major in [15u16, 19, 20] {
        let present = ApiInformation::IsApiContractPresentByMajor(&contract, major)?;
        println!("UniversalApiContract {major} present: {present}");
    }

    let credential_type = HSTRING::from("Windows.Security.Credentials.KeyCredential");
    let manager_type = HSTRING::from("Windows.Security.Credentials.KeyCredentialManager");
    for (type_name, method) in [
        (&credential_type, "RequestSignForWindowAsync"),
        (&credential_type, "RequestDeriveSharedSecretAsync"),
        (&manager_type, "RequestCreateForWindowAsync"),
    ] {
        let present = ApiInformation::IsMethodPresent(type_name, &HSTRING::from(method))?;
        println!("Method {method} present: {present}");
    }

    // OpenAsync does not show a prompt. It only finds the key.
    let open = KeyCredentialManager::OpenAsync(&HSTRING::from(KEY_NAME))?.join()?;
    println!("Spike key {KEY_NAME}: {}", status_text(open.Status()?));
    Ok(())
}

/// Makes or opens the key, asks for a gesture and prints the fingerprint.
fn run() -> windows::core::Result<()> {
    if !KeyCredentialManager::IsSupportedAsync()?.join()? {
        println!("Result: Windows Hello is not available for key credentials.");
        return Ok(());
    }

    println!("Bladesurge spike: Windows Hello asks for your gesture now.");
    println!("The Windows Hello prompt cannot show a text from this app (see docs/vault.md).");

    let Some(credential) = create_or_open()? else {
        return Ok(());
    };

    let challenge = CryptographicBuffer::CreateFromByteArray(CHALLENGE)?;
    bring_prompt_to_front();
    let signed = credential.RequestSignAsync(&challenge)?.join()?;
    let status = signed.Status()?;
    if status != KeyCredentialStatus::Success {
        println!(
            "Result: the signature did not complete: {}",
            status_text(status)
        );
        return Ok(());
    }

    let signature = signed.Result()?;
    let scheme = signature_scheme(&credential, &signature);
    let mut key = [0u8; 32];
    with_buffer_bytes(&signature, |bytes| {
        derive_key(bytes, &mut key);
    })?;

    println!("Signature length: {} bytes", signature.Length()?);
    println!("Signature scheme: {scheme}");
    println!("Key fingerprint: {}", fingerprint(&key));
    println!("Run the command again. The same fingerprint proves the same key.");
    key.zeroize();
    Ok(())
}

/// Deletes the spike key credential.
fn delete() -> windows::core::Result<()> {
    KeyCredentialManager::DeleteAsync(&HSTRING::from(KEY_NAME))?.join()?;
    println!("Spike key {KEY_NAME} deleted (DeleteAsync gives no status).");
    Ok(())
}

/// Makes the key on the first run. Opens it on the next runs.
fn create_or_open() -> windows::core::Result<Option<KeyCredential>> {
    let name = HSTRING::from(KEY_NAME);
    let open = KeyCredentialManager::OpenAsync(&name)?.join()?;
    if open.Status()? == KeyCredentialStatus::Success {
        println!("Opened the existing spike key.");
        return Ok(Some(open.Credential()?));
    }

    println!(
        "No spike key found. Making a new key. Windows Hello asks for a gesture for this step too."
    );
    bring_prompt_to_front();
    let created =
        KeyCredentialManager::RequestCreateAsync(&name, KeyCredentialCreationOption::FailIfExists)?
            .join()?;
    let status = created.Status()?;
    if status != KeyCredentialStatus::Success {
        println!("Result: the key was not made: {}", status_text(status));
        return Ok(None);
    }
    Ok(Some(created.Credential()?))
}

/// Derives the 32-byte vault key from the signature with HKDF-SHA256 (RFC 5869).
fn derive_key(signature: &[u8], key: &mut [u8; 32]) {
    let hkdf = Hkdf::<Sha256>::new(Some(HKDF_SALT), signature);
    hkdf.expand(HKDF_INFO, key)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
}

/// A short fingerprint of the key: the first 6 bytes of SHA-256(label || key).
fn fingerprint(key: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(FINGERPRINT_LABEL);
    hasher.update(key);
    let digest = hasher.finalize();
    digest[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// Gives the bytes of a WinRT buffer to `use_bytes` without a copy, then
/// writes zeros over the buffer.
fn with_buffer_bytes(buffer: &IBuffer, use_bytes: impl FnOnce(&[u8])) -> windows::core::Result<()> {
    let length = buffer.Length()? as usize;
    let access: IBufferByteAccess = buffer.cast()?;
    // SAFETY: Buffer() gives a pointer to `length` bytes that the buffer owns.
    // The buffer stays alive for the time of this function.
    let bytes = unsafe { std::slice::from_raw_parts_mut(access.Buffer()?, length) };
    use_bytes(bytes);
    bytes.zeroize();
    Ok(())
}

/// Finds the signature scheme: PKCS #1 v1.5 gives the same signature each
/// time. PSS adds a random salt, so each signature is different.
fn signature_scheme(credential: &KeyCredential, signature: &IBuffer) -> &'static str {
    let Ok(public_key) =
        credential.RetrievePublicKeyWithBlobType(CryptographicPublicKeyBlobType::BCryptPublicKey)
    else {
        return "unknown (no public key)";
    };
    let mut public_blob = windows::core::Array::<u8>::new();
    if CryptographicBuffer::CopyToByteArray(&public_key, &mut public_blob).is_err() {
        return "unknown (no public key bytes)";
    }
    let digest = Sha256::digest(CHALLENGE);

    let mut verdict = "unknown (no scheme verified)";
    let _ = with_buffer_bytes_copy(signature, |sig| {
        if verify_rsa(&public_blob, &digest, sig, Padding::Pkcs1) {
            verdict = "RSA PKCS #1 v1.5 with SHA-256 (deterministic)";
        } else if verify_rsa(&public_blob, &digest, sig, Padding::Pss) {
            verdict = "RSA PSS with SHA-256 (randomized)";
        }
    });
    verdict
}

/// Reads the bytes of a buffer without a change. The signature buffer is
/// erased later by `with_buffer_bytes`.
fn with_buffer_bytes_copy(
    buffer: &IBuffer,
    use_bytes: impl FnOnce(&[u8]),
) -> windows::core::Result<()> {
    let length = buffer.Length()? as usize;
    let access: IBufferByteAccess = buffer.cast()?;
    // SAFETY: see `with_buffer_bytes`.
    let bytes = unsafe { std::slice::from_raw_parts(access.Buffer()?, length) };
    use_bytes(bytes);
    Ok(())
}

enum Padding {
    Pkcs1,
    Pss,
}

/// Verifies an RSA signature with the Windows CNG primitives (BCrypt).
fn verify_rsa(public_blob: &[u8], digest: &[u8], signature: &[u8], padding: Padding) -> bool {
    let mut algorithm = BCRYPT_ALG_HANDLE::default();
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: plain CNG calls. Each handle is closed before return.
    unsafe {
        if BCryptOpenAlgorithmProvider(
            &mut algorithm,
            BCRYPT_RSA_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
        .is_err()
        {
            return false;
        }
        let imported = BCryptImportKeyPair(
            algorithm,
            None,
            BCRYPT_RSAPUBLIC_BLOB,
            &mut key,
            public_blob,
            0,
        );
        let ok = if imported.is_ok() {
            let status = match padding {
                Padding::Pkcs1 => {
                    let info = BCRYPT_PKCS1_PADDING_INFO {
                        pszAlgId: BCRYPT_SHA256_ALGORITHM,
                    };
                    BCryptVerifySignature(
                        key,
                        Some(&info as *const _ as *const _),
                        digest,
                        signature,
                        BCRYPT_PAD_PKCS1,
                    )
                }
                Padding::Pss => {
                    let info = BCRYPT_PSS_PADDING_INFO {
                        pszAlgId: BCRYPT_SHA256_ALGORITHM,
                        cbSalt: 32,
                    };
                    BCryptVerifySignature(
                        key,
                        Some(&info as *const _ as *const _),
                        digest,
                        signature,
                        BCRYPT_FLAGS(BCRYPT_PAD_PSS.0),
                    )
                }
            };
            let _ = BCryptDestroyKey(key);
            status.is_ok()
        } else {
            false
        };
        let _ = BCryptCloseAlgorithmProvider(algorithm, 0);
        ok
    }
}

/// A console program has no window, so the Windows Hello prompt can open
/// behind other windows. KeePassXC and Chromium use the same work-around.
/// This only moves the prompt window to the front. It sends no input.
fn bring_prompt_to_front() {
    thread::spawn(|| {
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(100));
            // SAFETY: FindWindowW and SetForegroundWindow only read and change window focus.
            if let Ok(window) = unsafe { FindWindowW(w!("Credential Dialog Xaml Host"), None) }
                && !window.is_invalid()
            {
                let _ = unsafe { SetForegroundWindow(window) };
                return;
            }
        }
    });
}

fn status_text(status: KeyCredentialStatus) -> &'static str {
    match status {
        KeyCredentialStatus::Success => "success",
        KeyCredentialStatus::UnknownError => "unknown error",
        KeyCredentialStatus::NotFound => "not found",
        KeyCredentialStatus::UserCanceled => "canceled by the user (or timed out)",
        KeyCredentialStatus::UserPrefersPassword => "the user prefers a password",
        KeyCredentialStatus::CredentialAlreadyExists => "the key already exists",
        KeyCredentialStatus::SecurityDeviceLocked => "the security device is locked",
        _ => "other status",
    }
}
