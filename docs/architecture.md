# Architecture

Bladesurge is a Cargo workspace with two crates.

## The crates

| Crate | Type | Content |
|---|---|---|
| `bladesurge-core` | Library | The logic. The module `accounts` holds the rules for a name, a rename and a remove (#13). The module `vault` holds the file format, the cipher, the key derivation and the records (#8). The module `riot` holds all knowledge of Riot Client: the session files, the lockfile, the calls of the local API, the process names, the sequence of a save (#9) and the sequence of a switch (#10). |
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
| `single_instance.rs` | The named mutexes: only one instance of the app, and only one switch, save or change of the list at a time |
| `popup_model.rs` | The state of the popup: the screens, the actions and the keyboard focus. It uses no GPUI, so the tests prove it |
| `popup_view.rs` | The look of the popup. It draws the state |
| `ui_text.rs` | All texts of the popup and of the tray icon |
| `theme.rs` | The colours, the sizes and the times of `DESIGN.md` |
| `assets.rs` | The fonts and the icons of the app, and the game icons from the files of Riot on the PC |
| `switch_task.rs` | The thread of a switch or of a change of the list, the events to the popup, the answers back, and the gate that stops a quit while the session files or the vault change |
| `work.rs` | The add, the rename and the remove of an account with the real vault, the recovery of a dead session, and the check of Riot Client after a restart. It blocks, so it does not run on the UI thread |
| `text_field.rs` | The text field for the name of an account. It follows the example `input.rs` of GPUI (Apache-2.0) |
| `tray_mark.rs` | The drawing of the tray icon |
| `windows_look.rs` | The colour of the taskbar, the animations, and the height of the popup window |
| `preview.rs` | The popup with synthetic accounts, only in the debug program: `--popup-preview <screen>`. It does not open while a game runs |
| `cli.rs` | The command line: no argument starts the app. `--vault-selftest`, `--save-active "<name>"`, `--list-accounts` and `--switch "<name>" lol` or `val` are commands for Onar |
| `hello.rs` | The Windows Hello key source. It is the real code behind the `KeySource` trait |
| `vault_file.rs` | The vault file store. It is the real code behind the `VaultStore` trait |
| `selftest.rs` | The vault self-test for Onar. It uses a temporary file, not the real vault |
| `riot_files.rs` | The files of Riot Client and the lockfile. It is the real code behind the `SessionFileSource` and `LockfileSource` traits |
| `riot_api.rs` | The local API of Riot Client with `ureq`. It is the real code behind the `ApiConnector` and `RiotClientApi` traits. It can send a request only to `127.0.0.1` |
| `processes.rs` | The process list of Windows. It is the real code behind the `ProcessSource` trait. It only reads |
| `save_cmd.rs` | The real save and restart, for the popup and for the command. The commands `--save-active` and `--list-accounts`. Only Onar runs `--save-active`, because it restarts Riot Client |
| `riot_writer.rs` | The write and the remove of the session files. It replaces a file in one step and refuses links. It is the real code behind the `SessionFileWriter` trait |
| `stopper.rs` | The forced stop of one client process. It examines the name on the same handle. It is the real code behind the `ProcessStopper` trait |
| `riot_installs.rs` | The install list of Riot: the program of Riot Client and the folders of League of Legends |
| `lol_api.rs` | The phase of the LoL client from its local API. It is the real code behind the `LolClientApi` trait |
| `riot_start.rs` | The start of Riot Client for a game. It is the real code behind the `ClientStarter` trait |
| `switch_parts.rs` | The real parts of a switch in one function. It blocks, so it does not run on the UI thread. The popup of #12 uses it |
| `switch_cmd.rs` | The command `--switch`: the questions, the steps, the recovery of a dead session and the result in the console. Only Onar runs it |

## The checks

The commands for the format, the build, the tests and the lint are in `AGENTS.md`.
