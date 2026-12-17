# Windows distribution proof (#35)

## Result on 2026-12-18

The proof passed on Windows 11 x64, build 26200, without elevation.
The tests used Rust 1.100.0 and the MSVC target. The test directory name included spaces and the letter Ω.
NSIS installed the synthetic app in a temporary directory. The proof kept the synthetic data outside that directory.
It did not use a production key, a vault, a Riot installation or a service account.

The proof is a separate Cargo workspace. The app does not import it.
Never use these public test seeds for a release. The program creates both packages locally.
It accepts only the compiler path and a private mutex test argument.

## Repeat the proof

Use a standard Windows 11 x64 account with the Rust MSVC build tools and Windows PowerShell.
Use the [NSIS 3.13 distribution](https://nsis.sourceforge.io/Download).
Run the commands below from the repository root.
The fixture needs no administrator rights, registry changes, developer account or remote update host.

The test used the NSIS installer archive from the WinGet NSIS.NSIS manifest for 3.13.
The SHA-256 value was `db9a1038bbc0e53fef24f423fd609979bd578e942f1be1198db186d1c42652a3`.
The commands use 7-Zip to extract that archive locally. They do not install NSIS on the PC.
Use a new tools folder for the first extraction. Reuse the verified compiler for later tests.

```powershell
$ErrorActionPreference = 'Stop'
$tools = New-Item -ItemType Directory -Path target/proof-tools
$uri = 'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13-setup.exe'
$archive = Join-Path $tools.FullName nsis.exe
curl.exe --fail --location --max-time 60 $uri --output $archive
if ($LASTEXITCODE -ne 0) { throw 'Download failed' }
$expected = 'db9a1038bbc0e53fef24f423fd609979bd578e942f1be1198db186d1c42652a3'
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) { throw 'Wrong NSIS archive' }
& "$env:ProgramFiles\7-Zip\7z.exe" x -otarget/proof-tools/nsis $archive
if ($LASTEXITCODE -ne 0) { throw 'Extraction failed' }
```

```powershell
$manifest = 'proofs/distribution/Cargo.toml'
cargo fmt --manifest-path $manifest --check
rustfmt --edition 2024 --check proofs/distribution/fixture.rs
cargo clippy --locked --manifest-path $manifest --all-targets -- -D warnings
cargo run --locked --manifest-path $manifest -- target/proof-tools/nsis/makensis.exe
```

The last command runs the checks. A failed assertion stops the proof with a nonzero exit code.
Allow at least 30 seconds for the intentional timeout. The final message confirms uninstall and data preservation.
The program removes its temporary directory at the end. The compiler stays in the ignored target folder.

## Tools and licences

| Tool | Version | Licence | Use |
|---|---|---|---|
| NSIS | 3.13 | zlib/libpng for the installer and default zlib module | Unicode, current user, silent test installation |
| self_update | 1.4.0 | MIT | Signature verification with the archive-zip and signatures features |
| zipsign-api | 0.3.0 | MIT option | The zipsign library signs the test ZIP files |
| zip | 9.9.0 | MIT | Write and read stored ZIP entries |
| ureq | 3.6.0 | MIT option | The updater requires an HTTP client at build time |
| windows | 0.62.2 | MIT option | Reuse the existing Windows mutex guard |
| tempfile | 3.27.0 | MIT option | Separate temporary directories and backup files |

The proof lockfile pins the dependencies. Cargo metadata reported a licence for every external Windows dependency.
The ZIP crate requires Rust 1.89. The update and signing libraries require 1.88.
The ureq build of self_update needed the native-tls feature. The test makes no HTTP requests.
The compiler warned about Windows compatibility behavior with the generic name `setup.exe`.
The final run used `proof-package.exe` without that warning.
See the [NSIS licence](https://nsis.sourceforge.io/License) and the [self_update feature list](https://docs.rs/self_update/latest/self_update/).
Review the actual release graph and bundled notices separately in #39.

## Evidence

| Check | Result and method |
|---|---|
| Install and restart | Pass. NSIS installed 0.1.0. The helper ran the installed image and checked its version. |
| Missing trust | Pass. The library accepted an empty key list without verification. The wrapper rejected the same call. Always reject an empty list first. |
| Authenticity | Pass. A trusted signature succeeded. The proof rejected an unsigned ZIP, a different key, modified bytes and a truncated download. |
| Identity | Pass. The signed identity entry binds the product, version, architecture and both format ranges. Wrong values failed. Equal and older versions failed. |
| Limits | Pass. The proof rejected a download above 4 MiB and an entry above the fixture limit. These limits suit the small test files only. |
| Paths | Pass. The proof rejected parent traversal, a drive path, an alternate stream, a nested name, an extra file and an actual Windows junction. |
| Locks | Pass. A second process could not acquire either test mutex until the first process released both. The test uses private names. |
| File access | Pass. Windows prevented a replacement while a read handle denied deletion. A second handle denied a staging write. |
| Space and interruptions | Pass. The proof injected zero available space, a partial write and interruptions on both sides of replacement. |
| Changed stage | Pass. The proof rejected changed bytes before and after the first staging check. It checked the installed bytes again before launch. |
| Failed start | Pass. A nonzero exit and a 30-second timeout each caused recovery. Only the synthetic child received a stop request. |
| Recovery | Pass. After each fault, the helper verified and launched 0.1.0. The synthetic user file retained its original bytes. |
| Update and uninstall | Pass. Version 0.1.1 started twice. The NSIS uninstaller removed the app. The separate data file stayed intact. |

## Findings for review

Use the verification function with a nonempty list of trusted public keys.
The signature includes the ZIP file name. Preserve that name in a private staging directory.
Authenticate before opening entries. The proof accepts only the two expected names in order.
It reads bounded entries into memory. Archive paths never select an output path.
The test uses fixed identity bytes. The real release must derive the expected version from the approved release configuration.

The helper retains a verified copy of the previous image until the new process reports success.
The old and new images use the same path. Recovery changes the executable only.
For #16 and #36, the proposed stable entry is `%LOCALAPPDATA%\Programs\Bladesurge\Bladesurge.exe`.
Keep the launcher separate from the vault. Onar must review the path, helper and recovery design before production integration.

The proof compares both images with trusted bytes in memory. An independent restart needs durable authenticated state.
The proof injects interruptions. It does not cut power, exhaust the disk or change Windows access control lists.
The test uses a real junction but does not prove safety against a concurrent parent-directory replacement.
The separate check and rename leave a race. The helper checks the bytes again under a read handle before it starts the image.
Production must protect the path through replacement and handle an interrupted rollback.
The test validates the signed architecture claim. Release tooling must also check the actual executable architecture.
The proof checks mutex contention. The running app and helper still need an explicit handover.
The synthetic process reports a version. The real startup check must also confirm configuration, instance ownership and tray readiness.
Verify failed-version suppression, two upgrades, process termination and data compatibility in #37 and #40.
Use a clean second PC for runtime requirements, publisher warnings, repair and actual uninstall choices.
