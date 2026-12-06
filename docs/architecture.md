# Architecture

Bladesurge is a Cargo workspace with two crates.

## The crates

| Crate | Type | Content |
|---|---|---|
| `bladesurge-core` | Library | The logic. The module `vault` holds the file format, the cipher, the key derivation and the records (#8). The module `riot` holds all knowledge of Riot Client: the session files, the lockfile, the calls of the local API, the process names, and the sequence of a save (#9). The sequence of an account switch comes later (#10). |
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
| `cli.rs` | The command line: no argument starts the app. `--vault-selftest`, `--save-active "<name>"` and `--list-accounts` are commands for Onar |
| `hello.rs` | The Windows Hello key source. It is the real code behind the `KeySource` trait |
| `vault_file.rs` | The vault file store. It is the real code behind the `VaultStore` trait |
| `selftest.rs` | The vault self-test for Onar. It uses a temporary file, not the real vault |
| `riot_files.rs` | The files of Riot Client and the lockfile. It is the real code behind the `SessionFileSource` and `LockfileSource` traits |
| `riot_api.rs` | The local API of Riot Client with `ureq`. It is the real code behind the `ApiConnector` and `RiotClientApi` traits. It can send a request only to `127.0.0.1` |
| `processes.rs` | The process list of Windows. It is the real code behind the `ProcessSource` trait. It only reads |
| `save_cmd.rs` | The commands `--save-active` and `--list-accounts`. Only Onar runs `--save-active`, because it closes Riot Client |

## The checks

The commands for the format, the build, the tests and the lint are in `AGENTS.md`.
