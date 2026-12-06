# Architecture

Bladesurge is a Cargo workspace with two crates.

## The crates

| Crate | Type | Content |
|---|---|---|
| `bladesurge-core` | Library | The logic. It holds the vault now: the file format, the cipher, the key derivation and the records (#8). The session logic and the sequence of an account switch come later (#9, #10). |
| `bladesurge` | Program | The tray app: the tray icon, the popup and the Windows code. It uses the core. |

## The rule for the core

The core has no UI and no Windows calls. It forbids `unsafe` code (`#![forbid(unsafe_code)]`).

The core reaches these things only through traits:

- Windows (for example, Windows Hello)
- the files
- the processes
- the local API of Riot Client

The app holds the real code behind these traits. Tests of the core use fakes. This way, the tests do not touch Riot Client, a game or the PC of the user.

## The app modules

| Module | Content |
|---|---|
| `main.rs` | The start, the event loop and the quit |
| `config.rs` | The times and the sizes (one place) |
| `tray.rs` | The tray icon, the menu and the tray events |
| `popup.rs` | The popup window, its place, and its open and close logic |
| `log.rs` | The log lines to the standard error output |
| `single_instance.rs` | The named mutex that allows only one instance |
| `cli.rs` | The command line: no argument starts the app. `--vault-selftest` runs the vault self-test |
| `hello.rs` | The Windows Hello key source. It is the real code behind the `KeySource` trait |
| `vault_file.rs` | The vault file store. It is the real code behind the `VaultStore` trait |
| `selftest.rs` | The vault self-test for Onar. It uses a temporary file, not the real vault |

## The checks

The commands for the format, the build, the tests and the lint are in `AGENTS.md`.
