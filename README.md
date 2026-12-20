# Bladesurge

[![CI](https://github.com/OnarYusifov/bladesurge/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/OnarYusifov/bladesurge/actions/workflows/ci.yml)

Bladesurge is a small tray app for Windows that switches the Riot account in Riot Client. You select an account and a game. Bladesurge closes Riot Client, restores the saved session of that account and opens Riot Client at the game.

It saves sessions in an encrypted vault that only Windows Hello can open. It does not save passwords.

![The tray popup of Bladesurge with two accounts. Each account has a button for League of Legends and a button for VALORANT.](docs/screenshots/popup.png)

**Status:** in development. The app has no installer and no download yet. See [Status](#status).

## What a switch does

1. You click the game button of an account in the tray popup.
2. Windows Hello asks for your face, your fingerprint or your PIN.
3. Bladesurge asks Riot Client to close. If a match can be in progress, it asks you first.
4. Bladesurge decrypts the session of the account and writes it to the session files of Riot Client.
5. Bladesurge starts Riot Client at the selected game.
6. Bladesurge erases the key and the decrypted session from its memory.

## Security design

| Subject | Design |
|---|---|
| What the vault holds | The session files of Riot Client for each account. It holds no password. |
| Cipher | AES-256-GCM. Each write uses a new random nonce. The file header is authenticated data. |
| Key | Windows Hello signs a random challenge. HKDF-SHA256 makes the vault key from the signature. No key file is on the disk. |
| Key storage | The private key stays in the Windows Hello container. The TPM protects it, if the PC has a TPM. |
| Memory | A key and a decrypted session stay in memory only for one save or one switch. Then `zeroize` writes zeros over them. |
| Cryptography code | Only maintained packages (`aes-gcm`, `hkdf`, `sha2`). The project has no custom cipher. |

The full design and the research are in [`docs/vault.md`](docs/vault.md).

### Known limits

- The vault protects a copied vault file and a locked PC. It does not protect against malware that runs as the same Windows user.
- The session of the active account stays in the session files of Riot Client while you play. Riot Client needs it there.
- A reset of the Windows Hello PIN, a new PC or a new Windows installation makes the vault unreadable. Then you sign in to each account again.

### What Bladesurge does not do

- It does not store a Riot password, and it does not type one into a sign-in form.
- It does not touch a game: no code injection, no memory reads, no debugger and no input automation.
- It sends nothing to a server of Riot. It uses only the local API of Riot Client and of the League client on the loopback address.
- It contains no artwork of Riot. It reads the game icons from the files of the games on your PC.

## How it is built

- **Language:** Rust (edition 2024).
- **UI:** [GPUI](https://www.gpui.rs/), with the `tray-icon` crate for the tray icon.
- **Platform:** Windows 11 on a 64-bit Intel or AMD PC.

The workspace has two crates:

| Crate | Content |
|---|---|
| `bladesurge-core` | The logic: the accounts, the vault and the rules for Riot Client. It has no UI and no Windows calls, and it forbids `unsafe` code. |
| `bladesurge` | The tray app: the tray icon, the popup and the Windows code. |

The core reaches Windows, the files, the processes and the local API only through traits. Thus the tests use fakes, and they do not touch Riot Client, a game or the PC. The repo has 458 tests. See [`docs/architecture.md`](docs/architecture.md).

## Build and checks

You need the Rust toolchain. The file `rust-toolchain.toml` selects the version.

| Task | Command |
|---|---|
| Build | `cargo build` |
| Run the tests | `cargo test` |
| Check the format | `cargo fmt --check` |
| Lint | `cargo clippy --all-targets -- -D warnings` |
| Run the app | `cargo run -p bladesurge` |

GitHub Actions runs the format check, the lint, the build and the tests on each PR and on each push to `main`. The badge at the top shows the result for `main`.

## Status

These functions work: the tray popup can switch, add, rename and remove accounts.

These functions are planned: recovery of a dead session, automatic capture of a sign-in, protection of the League settings, start with Windows, the installer and the updates. The plan is in [`docs/distribution-plan.md`](docs/distribution-plan.md).

## How the project works

Onar Yusifov makes each decision, reviews the results and does each test with a real account. AI agents write the code and the docs. The rules are in the working agreement (issue #1), and each job is a GitHub issue with a plan.

| Document | Content |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | The workflow, the labels and the milestones |
| [`AGENTS.md`](AGENTS.md) | The instructions for the agents |
| [`docs/decisions.md`](docs/decisions.md) | All decisions, with the date and the reason |
| [`docs/riot-session.md`](docs/riot-session.md) | The research on the session of Riot Client |
| [`DESIGN.md`](DESIGN.md) | The visual design |
| [`docs/glossary.md`](docs/glossary.md) | The words of the project |
| [`docs/figma-distribution-audit.md`](docs/figma-distribution-audit.md) | The design review |
| [`docs/next-model-handoff.md`](docs/next-model-handoff.md) | The handoff notes for the next agent |

## Notice

Bladesurge is not a product of Riot Games, and Riot Games did not approve it. Riot Games does not officially support the local API of its clients for other applications. If you use Bladesurge, you accept the risk for your Riot account.

Bladesurge isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

## Licence

The code is under the [MIT licence](LICENSE).

The app contains the Inter fonts (SIL Open Font License) and icons from Lucide (ISC licence). Their licence files are in `crates/bladesurge/assets`. The mark of Bladesurge is part of the design of this project. See [`DESIGN.md`](DESIGN.md).
