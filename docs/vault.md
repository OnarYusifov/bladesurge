# The vault

This document gives the design of the encrypted vault and of the key that opens it. It is the result of the research #5. The spike is in `spikes/hello-key/` on the branch `docs/5-vault-key`. That branch is not merged.

For distribution, Windows Hello remains required. The fallback in section 9 is historical research, not a planned feature.
Issue #34 adds a confirmed reset flow. It must preserve the old vault until confirmation and safe replacement.
See [the distribution plan](distribution-plan.md), sections 6 and 10, for the current operation and reset requirements.

The status of each fact is one of these:

- **Source**: a link to a document or to source code.
- **Spike**: a result of the spike on the PC of Onar.
- **Not proven**: the research did not find a fact. The text tells how to find it.

## Summary

| Question | Short answer |
|---|---|
| 1. Which API | `KeyCredentialManager`. The app signs a challenge and derives the vault key from the signature. The CNG Passport provider needs undocumented properties. |
| 2. The same key each time | Yes. Onar ran the spike two times on 2026-12-06. The signature is RSA PKCS #1 v1.5 with SHA-256, and the two fingerprints are the same. The Microsoft page says "PSS", which is not correct for this PC. |
| 3. `UserConsentVerifier` | The design does not use it. |
| 4. Rust package | `windows` 0.62 (Microsoft). It is the version of the GPUI tree. The spike used 0.101. |
| 5. Known tools | KeePassXC, KeePassWinHello and Chromium. The defects are in the section "Known tools". |
| 6. A PIN change, a reset | A PIN change and a new fingerprint keep the key. A reset of Windows Hello deletes the key. Then Onar saves the sessions again. |
| 7. The prompt text | The app cannot set the text with `RequestSignAsync`. A text does not prove the caller, because malware can set the same text. |
| 8. Cipher | AES-256-GCM from the `aes-gcm` crate. The key comes from HKDF-SHA256. `zeroize` erases the key. |
| 9. Fallback | Argon2id (256 MiB, 3 passes, 4 lanes) and a DPAPI secret, combined with HKDF-SHA256. |
| 10. Threat model | The vault protects a copied vault file and a locked PC. It does not protect against malware that runs as Onar. |

**Recommendation:** Windows Hello with `KeyCredentialManager`. The condition was that the spike gives the same fingerprint two times. The condition is satisfied (2026-12-06). The last section gives the reasons.

## 1. The API

Windows gives two APIs for a key that needs a Windows Hello gesture.

### `KeyCredentialManager` (WinRT)

- The API makes an RSA 2048-bit key pair for the current user and the app. ([KeyCredentialManager], [RequestCreateAsync])
- `KeyCredential.RequestSignAsync` "prompts the user to cryptographically sign data". Each call shows a Windows Hello prompt. ([RequestSignAsync], [KeePassXC source])
- The private key stays in the Windows Hello container. The TPM protects it, if the PC has a TPM. The key cannot be exported. ([How Windows Hello works])
- The PC of Onar has a TPM 2.0 that is ready for storage. (A query on the PC of Onar with `tpmtool getdeviceinformation`, 2026-12-06)
- KeePassXC and Chromium use this API in Win32 apps. ([KeePassXC source], [Chromium source])

The vault key comes from the signature:

1. The vault header holds a random 32-byte challenge.
2. The app asks Windows Hello to sign the challenge. Onar does the gesture.
3. The app puts the signature into HKDF-SHA256 ([RFC 5869]) and gets a 32-byte key.

KeePassXC uses the same method, but it uses SHA-256 in place of HKDF. ([KeePassXC source], line 88)

### The Microsoft Passport key storage provider (CNG)

- The keys of `KeyCredentialManager` are in the CNG provider "Microsoft Passport Key Storage Provider". ([Microsoft Q&A])
- With CNG, an app can make an RSA decryption key in that provider. It encrypts with the public key without a prompt. The decryption needs a gesture. ([KeePassWinHello source])
- CNG lets the app set the prompt text (`NCRYPT_USE_CONTEXT_PROPERTY`) and the parent window (`NCRYPT_WINDOW_HANDLE_PROPERTY`). ([CNG key properties])
- But a key that needs a gesture for each use needs the undocumented properties `NgcCacheType` and `PinCacheIsGestureRequired`. Microsoft did not answer the question about them. ([KeePassWinHello source], [Microsoft Q&A], [KeePassWinHello #112])
- The KeePassWinHello issue tracker has many reports of `NCryptDecrypt` errors, also with face recognition. ([KeePassWinHello issues], [KeePassWinHello #120])

### The comparison

| Point | `KeyCredentialManager` | CNG Passport provider |
|---|---|---|
| Documented | Yes | The gesture properties are not documented |
| A gesture for each use | Yes | Only with undocumented properties |
| The prompt text | Not with `RequestSignAsync` | Yes |
| The parent window | Only with the new `...ForWindowAsync` methods | Yes |
| The same result each time | Not proven, see section 2 | Yes, an RSA decryption always gives the same data |
| Used by | KeePassXC, Chromium | KeePassWinHello |

**Selection:** `KeyCredentialManager`. It is documented and two large projects use it. The CNG provider is the plan B if the signature is not the same each time.

### New methods on the PC of Onar

The Microsoft pages list new methods with no description: `RequestSignForWindowAsync`, `RequestCreateForWindowAsync`, `RequestDeriveSharedSecretAsync`, and a `RequestCreateAsync` with a `message` and a cache configuration. They are in `UniversalApiContract` 19 and are marked "prerelease". ([KeyCredential], [KeyCredentialManager], [RequestCreateAsync])

- The PC of Onar has `UniversalApiContract` 19 and the three methods. (Spike: `hello-key check`)
- The `windows` crate 0.101 does not have these methods yet. (Spike: the crate source)
- Do not use them before Microsoft documents them. A later issue can use `RequestSignForWindowAsync` to attach the prompt to the tray window.

## 2. The same key each time

The vault key is correct only if the signature of the same challenge is the same each time.

- RSA PKCS #1 v1.5 signatures are deterministic. RSA PSS signatures have a random salt, so each signature is different.
- The Microsoft page says: "Signature Format: PKCS #1 RSA PSS with SHA256". ([KeyCredentialManager])
- Chromium says that the key "comes in any algorithm you want, as long as it's RSA 2048" and selects `RSA_PKCS1_SHA256`. ([Chromium source], `SelectAlgorithm`)
- KeePassXC derives its key from the signature since version 2.7.0 (2022). If the signature changed, the quick unlock would always fail. ([KeePassXC PR #7384], [KeePassXC source])

The two sources do not agree. The spike gives the answer in two ways:

1. It verifies the signature with the public key, first as PKCS #1 v1.5, then as PSS. It prints the line `Signature scheme:`.
2. Two runs must print the same `Key fingerprint:`.

**Status: proven on the PC of Onar (2026-12-06).** Onar ran the spike two times. Each run printed `Signature scheme: RSA PKCS #1 v1.5 with SHA-256 (deterministic)`, a signature of 256 bytes, and the same key fingerprint. See the section "The spike".

A Windows update can change the scheme. The app must then tell Onar that the vault key is different, and use the recovery of section 6. A test in the app can compare a stored fingerprint of the key with the new one before a decryption.

If the signature is PSS, the design changes to plan B: the CNG Passport provider with an RSA decryption key.

## 3. `UserConsentVerifier`

`UserConsentVerifier.RequestVerificationAsync` gives only "verified" or "not verified". It does not release a key. Malware can patch the app and skip the check. The design does not use `UserConsentVerifier`. Only the signature of the TPM key gives the vault key.

## 4. The Rust package

- `windows` 0.62, the official Microsoft crate ([windows-rs]). The app uses this version because the GPUI tree uses it. The spike used 0.101.0.
- The features of the app: `Foundation`, `Security_Credentials`, `Security_Cryptography`, `Storage_Streams`, `Win32_System_WinRT` and `Win32_UI_WindowsAndMessaging`, with the other `Win32` features that the tray code needs.
- `windows-future` gives `IAsyncOperation::join()`, which waits for the operation. The app uses it through the `windows` crate.
- `IBufferByteAccess` gives the bytes of the signature buffer without a copy. The app can then write zeros over the buffer.

## 5. Known tools

### KeePassXC (`KeyCredentialManager`)

- The method: sign a random challenge, SHA-256 of the signature, AES-256-GCM. ([KeePassXC PR #7384], [KeePassXC source])
- KeePassXC keeps the encrypted data only in memory. Quick unlock works only while KeePassXC runs. ([KeePassXC source], `m_encryptedKeys`)

The defects:

| Defect | Source |
|---|---|
| A crash when Windows Hello becomes unavailable during the session, for example in a Remote Desktop session | [KeePassXC b84d38e] (#7890) |
| A crash in `RequestSignAsync` on some PCs | [KeePassXC ed693e1] (#7977) |
| The prompt opens behind other windows. KeePassXC tries 3 times to bring it to the front | [KeePassXC ed693e1] (#8120), [KeePassXC #11864] |
| After a Windows update, Windows Hello failed until the user enrolled Windows Hello again | [KeePassXC #13595], [KeePassXC #13707] |
| Windows Hello does not work in a Remote Desktop session | [KeePassXC #13609], [KeePassXC b84d38e] |

### KeePassWinHello (CNG Passport provider)

| Defect | Source |
|---|---|
| Many `NCryptDecrypt` errors `0x80098044`, often with face recognition | [KeePassWinHello #120], [KeePassWinHello issues] |
| The method needs the undocumented property `NgcCacheType` | [KeePassWinHello #112], [Microsoft Q&A] |
| Any process of the user can show a prompt to decrypt stolen data. A user asked for a way to verify the prompt | [KeePassWinHello #106] |

### Chromium (`KeyCredentialManager`)

- Chromium uses the API for its user-verifying keys. ([Chromium source])
- Chromium notes a Windows bug: the prompt "appears under all other windows, at least when invoked from a Win32 app". Chromium searches for the window class `Credential Dialog Xaml Host` and brings it to the front. ([Chromium source])

The spike uses the same work-around. It only changes the focus of the window. It sends no input.

## 6. A PIN change, a new fingerprint, a reset

A Windows Hello container has one authentication key. Each protector (the PIN, a fingerprint, a face) encrypts its own copy of that key. ([How Windows Hello works])

| Event | Result for the vault key | Status |
|---|---|---|
| Onar changes the Windows Hello PIN | The PIN protector changes. The keys stay. The vault opens. | Source: [How Windows Hello works]. Not proven with the spike. |
| Onar adds a fingerprint or a face | A new protector. The keys stay. The vault opens. | Source: [How Windows Hello works]. Not proven with the spike. |
| Onar resets the PIN ("I forgot my PIN") or removes Windows Hello | A destructive reset deletes "any keys or certificates added to their Windows Hello container". The vault cannot open. | Source: [PIN reset] |
| A Windows update breaks the enrollment | KeePassXC users had to enroll Windows Hello again. The key can be lost. | Source: [KeePassXC #13595], [KeePassXC #13707] |
| Onar uses a new PC or reinstalls Windows | The key is bound to the TPM of this PC. The vault cannot open. | Source: [How Windows Hello works] |

**The recovery needs no password:**

1. Bladesurge tells Onar that the vault key is gone. The status is `NotFound`, or the decryption fails.
2. Bladesurge deletes the old vault and makes a new key. This needs one gesture.
3. For each account, Onar signs in by hand with "Stay signed in". Bladesurge saves the new session. This is the same flow as a dead session (#1).

A test for Onar, after the first spike runs: change the PIN, run the spike, and compare the fingerprint.

## 7. The prompt text

- `RequestSignAsync` has no parameter for a text. A user reports that the text is always "For security, an application needs to verify your identity". ([RequestSignAsync], [Microsoft Q&A])
- The new `RequestCreateAsync` has a `message` parameter, but only for the creation of the key, and it is not documented. ([RequestCreateAsync])
- CNG can set a text with `NCRYPT_USE_CONTEXT_PROPERTY`. ([CNG key properties])

**A text does not identify the caller.** Each program of Onar can set the same text, also malware. So the text cannot tell a prompt of Bladesurge from a prompt of malware.

The rule for Onar: a Bladesurge prompt comes only directly after a click on LoL or VAL in the tray. If a prompt comes at another time, cancel it.

## 8. The cipher and the memory

### The vault file

| Item | Selection | Reason |
|---|---|---|
| Cipher | AES-256-GCM | An authenticated cipher. A changed file fails the decryption. |
| Package | `aes-gcm` 0.11 (RustCrypto) | NCC Group audited an earlier version (2020) with "no significant findings". ([aes-gcm]) |
| Key | 32 bytes from HKDF-SHA256 (`hkdf` 0.13, `sha2` 0.11) | A reviewed key derivation ([RFC 5869]). |
| Nonce | 96 bits from the OS random source (`getrandom` 0.4) for each write | Few writes, so a random nonce is safe. |
| Associated data | All bytes before the nonce | A changed header or index fails the decryption. |

The file format (version 1):

| Field | Size | Content |
|---|---|---|
| Magic | 4 bytes | `BSV1` |
| Key method | 1 byte | 1 = Windows Hello, 2 = PIN fallback |
| Challenge or salt | 32 bytes | The random challenge (Windows Hello) or the Argon2id salt (fallback) |
| Index length | 4 bytes | The size of the index in bytes (little-endian). The maximum is 64 KiB. |
| Index | the index length | Plain text: an identifier and a name for each account. No key is necessary to read it. |
| Nonce | 12 bytes | Random, new for each write |
| Ciphertext | the rest, without the tag | The encrypted sessions of the accounts |
| Tag | 16 bytes | The tag of AES-256-GCM, at the end of the file |

The associated data is all bytes before the nonce. The HKDF salt is the challenge. The info text is `Bladesurge vault key v1`.

- The app writes a temporary file, then renames it over the vault. A crash does not damage the vault.
- The challenge stays the same for the life of the vault. A new challenge needs a new gesture.

### The key in memory

1. One click on LoL or VAL starts one switch.
2. One gesture gives the signature. The app derives the key from the signature buffer in place (`IBufferByteAccess`, no copy). Then `zeroize` writes zeros over the buffer.
3. The app decrypts the vault into a buffer of type `Zeroizing<Vec<u8>>`.
4. The app writes the session of the selected account to the session file of Riot Client.
5. The app drops the key and the plain text. `zeroize` writes zeros over them.

If Onar must sign in by hand (a dead session), the app asks for a gesture again to save the new session. It does not keep the key.

The limits of the erase:

- `zeroize` erases only the memory of Bladesurge. Windows Hello and the WinRT runtime can keep their own copies. The app cannot erase them.
- Packages and the compiler can leave copies on the stack that the app cannot erase. `hkdf` drops its intermediate key and its last block without an erase. For a 32-byte output, this block is the vault key. A move of the AES key schedule can also leave a copy. These copies stay until other data writes over them.
- Windows can write memory to the page file or to the hibernation file. `VirtualLock` lowers this risk for small buffers. A later issue can add it.
- A crash dump can contain the key. The app can turn off the crash dumps of Windows Error Reporting for its process.

## 9. The fallback: a PIN with Argon2id and DPAPI

Use the fallback only if Windows Hello does not work.

1. On the first start, the app makes a random 32-byte secret. `CryptProtectData` (DPAPI, user scope) encrypts it. The app stores the result next to the vault. ([CryptProtectData])
2. On a switch, Onar types the PIN. The app runs Argon2id on the PIN with the salt from the header.
3. `CryptUnprotectData` gives the 32-byte secret. No prompt.
4. The vault key is HKDF-SHA256 over the two values: the Argon2id output and the DPAPI secret.

The Argon2id parameters (`argon2` 0.6, RustCrypto):

| Parameter | Value | Reason |
|---|---|---|
| Memory | 262144 KiB (256 MiB) | Above the RFC 9106 second option (64 MiB) and the OWASP minimum (19 MiB). ([RFC 9106], [OWASP]) |
| Passes | 3 | The RFC 9106 second option. ([RFC 9106]) |
| Lanes | 4 | The RFC 9106 value. ([RFC 9106]) |
| Salt | 16 random bytes | ([RFC 9106]) |
| Output | 32 bytes | The input to HKDF |
| PIN | 8 digits or more | A 6-digit PIN has only 1,000,000 values |

Tune the memory on the PC of Onar, so that one unlock takes 0.5 to 1 second. The parameters are data in the header, so a change does not break old vaults.

The weakness of the fallback: DPAPI releases the secret to each process of Onar without a prompt. Malware that runs as Onar gets the secret and the vault file. Then it can try all PINs offline. 1,000,000 PINs at 1 second each is 12 days on one core, and less on many cores. Windows Hello has no such weakness, because the TPM limits the PIN attempts. ([How Windows Hello works])

## 10. The threat model

### The vault protects against these attacks

| Attack | Why the vault protects |
|---|---|
| A person copies the vault file (a backup, a cloud sync, a stolen disk) | The key is in the TPM of this PC. The file alone gives nothing. |
| A person at the PC when it is locked | Windows Hello needs the PIN or the face or the finger of Onar. |
| A person tries many PINs | The TPM blocks the attempts (anti-hammering). |
| A changed vault file | AES-GCM fails the decryption. |
| A memory dump of Bladesurge between switches | The key and the plain text are not in memory between switches. |

### The vault does not protect against these attacks

| Attack | Why not |
|---|---|
| **The session file during the play.** | The session of the active account is in plain text in the session file of Riot Client while Onar plays. Any program of Onar can read it. This is a known limit of #1. |
| **Malware shows its own prompt.** | Malware that runs as Onar can call Windows Hello and ask for a gesture. If Onar does the gesture, the malware gets the signature. The prompt text does not tell the caller. |
| **Malware opens the key of Bladesurge.** | Not proven. Microsoft says that the key is "for the current user and application". For an app without a package, the research did not find what "application" means. The test is in "The spike". |
| Malware that runs as Onar during a switch | It can read the memory of Bladesurge or change the program. A user-mode app cannot stop this. |
| Malware with administrator rights | It can read all memory and change Windows. |
| A person who knows the PIN and has the PC | Windows Hello accepts the PIN. |
| The fallback, malware as Onar | DPAPI gives the secret without a prompt. The malware can try all PINs offline. |
| Riot Client and Riot servers | The vault does not change how Riot Client protects a session. |

## The spike

The spike is in `spikes/hello-key/`. It uses only synthetic data. It does not read a Riot file.

| Command | Prompt | Result |
|---|---|---|
| `hello-key check` | No | Shows the support, the API contracts and whether the spike key exists |
| `hello-key run` | Yes | Makes or opens the key, signs a fixed challenge, prints the scheme and a 12-character fingerprint of the derived key |
| `hello-key delete` | No | Deletes the spike key |

The fingerprint is the first 6 bytes of SHA-256 over a label and the key. The spike never prints the key or the signature.

### The results on 2026-12-06

| Check | Result |
|---|---|
| `cargo build` | Passes. Also `cargo fmt --check` and `cargo clippy -- -D warnings`. |
| `hello-key check` | Supported: true. `UniversalApiContract` 19: true. The three new methods: present. Spike key: not found. |
| `hello-key run`, one time | The prompt for the creation of the key opened. Nobody answered in 120 seconds, so the run stopped. No key was made. |
| Two runs with the same fingerprint | Proven. Onar did the gestures on 2026-12-06. Both runs: "Opened the existing spike key", 256 bytes, RSA PKCS #1 v1.5 with SHA-256, the same fingerprint. |
| A PIN change keeps the key | Not proven. Optional test 2. |
| Another program of Onar can open the key | Not proven. Optional test 1. |

### The steps for Onar

Run these commands in PowerShell, in the folder of the repo:

```powershell
cd spikes/hello-key
cargo run -- run
cargo run -- run
```

- The first run shows two prompts: one to make the key, one to sign.
- The second run shows one prompt.
- Compare the two `Key fingerprint:` lines. They must be the same.
- Write the `Signature scheme:` line in the issue.

Optional tests:

1. **The key is bound to the program?** Copy `target\debug\hello-key.exe` to another folder and run `hello-key.exe check` there. If the result is "success", another program of Onar can open the key.
2. **A PIN change.** Change the Windows Hello PIN, then run `cargo run -- run`. The fingerprint must not change.
3. **The clean-up.** Run `cargo run -- delete`.

## Recommendation

**Use Windows Hello with `KeyCredentialManager`.** The condition was that the two runs of the spike give the same fingerprint. Onar proved it on 2026-12-06.

The reasons:

- The TPM holds the key. A copied vault file gives nothing, and the TPM stops a PIN search. The fallback cannot give this.
- The API is documented. KeePassXC and Chromium use it in Win32 apps.
- Onar selected this method on 2026-12-06 and knows the two limits.

If the fingerprints are different, use plan B: the CNG Passport provider with an RSA decryption key. If plan B also fails, use the fallback with a PIN of 8 digits or more.

[KeyCredentialManager]: https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredentialmanager
[KeyCredential]: https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredential
[RequestSignAsync]: https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredential.requestsignasync
[RequestCreateAsync]: https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredentialmanager.requestcreateasync
[How Windows Hello works]: https://learn.microsoft.com/en-us/windows/security/identity-protection/hello-for-business/how-it-works
[PIN reset]: https://learn.microsoft.com/en-us/windows/security/identity-protection/hello-for-business/pin-reset
[CNG key properties]: https://learn.microsoft.com/en-us/windows/win32/seccng/key-storage-property-identifiers
[CryptProtectData]: https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata
[Microsoft Q&A]: https://learn.microsoft.com/en-us/answers/questions/2100684/undocumented-usage-of-ncrypt-api-for-microsoft-pas
[KeePassXC source]: https://github.com/keepassxreboot/keepassxc/blob/develop/src/quickunlock/WindowsHello.cpp
[KeePassXC PR #7384]: https://github.com/keepassxreboot/keepassxc/pull/7384
[KeePassXC b84d38e]: https://github.com/keepassxreboot/keepassxc/commit/b84d38e7fb764ad2e9b228a62b3ac771de8a80cd
[KeePassXC ed693e1]: https://github.com/keepassxreboot/keepassxc/commit/ed693e146
[KeePassXC #11864]: https://github.com/keepassxreboot/keepassxc/issues/11864
[KeePassXC #13595]: https://github.com/keepassxreboot/keepassxc/issues/13595
[KeePassXC #13609]: https://github.com/keepassxreboot/keepassxc/issues/13609
[KeePassXC #13707]: https://github.com/keepassxreboot/keepassxc/issues/13707
[KeePassWinHello source]: https://github.com/sirAndros/KeePassWinHello/blob/master/src/AuthProviders/WinHelloProvider.cs
[KeePassWinHello issues]: https://github.com/sirAndros/KeePassWinHello/issues
[KeePassWinHello #106]: https://github.com/sirAndros/KeePassWinHello/issues/106
[KeePassWinHello #112]: https://github.com/sirAndros/KeePassWinHello/issues/112
[KeePassWinHello #120]: https://github.com/sirAndros/KeePassWinHello/issues/120
[Chromium source]: https://chromium.googlesource.com/chromium/src/+/main/crypto/user_verifying_key_win.cc
[windows-rs]: https://github.com/microsoft/windows-rs
[aes-gcm]: https://github.com/RustCrypto/AEADs/tree/master/aes-gcm
[RFC 5869]: https://www.rfc-editor.org/rfc/rfc5869
[RFC 9106]: https://www.rfc-editor.org/rfc/rfc9106#section-4
[OWASP]: https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html#argon2id
