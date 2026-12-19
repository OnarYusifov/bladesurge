//! The times and the sizes of the app. All values are in this one place.

use std::time::Duration;

/// The space between the popup and the edge of the work area or the icon.
pub const SCREEN_MARGIN: f32 = 8.0;
/// A click on the icon closes the popup by focus loss first. A click that
/// comes in this time after a close does not open the popup again.
pub const REOPEN_GUARD: Duration = Duration::from_millis(400);
/// The focus loss can come a moment before the tray event of the mouse-down.
/// A close this much before the mouse-down still counts as a close by this click.
pub const PRESS_MARGIN: Duration = Duration::from_millis(100);
/// The name of the mutex that makes sure that only one instance runs.
pub const INSTANCE_MUTEX_NAME: &str = "Local\\Bladesurge.SingleInstance";
/// The name of the mutex that allows only one switch or save at a time, in the
/// popup and in the commands.
pub const CHANGE_MUTEX_NAME: &str = "Local\\Bladesurge.AccountChange";
/// The name of the Windows Hello key of the vault.
pub const HELLO_KEY_NAME: &str = "Bladesurge";
/// The name of the app folder in `%LOCALAPPDATA%`.
pub const APP_DATA_DIR_NAME: &str = "Bladesurge";
/// The name of the vault file in the app folder.
pub const VAULT_FILE_NAME: &str = "vault.bsv";
/// The file for setup and user choices in the same folder.
pub const PREFERENCES_FILE: &str = "preferences.json";
pub const PREFERENCES_LIMIT: u64 = 16 * 1024;
/// The name of the file of the vault self-test, in the temp folder of the system.
pub const SELFTEST_FILE_NAME: &str = "bladesurge-selftest.bsv";
/// The name of the environment variable for the local app data folder.
pub const LOCAL_APP_DATA_VAR: &str = "LOCALAPPDATA";
/// The `Data` folder of Riot Client, below `%LOCALAPPDATA%`.
pub const RIOT_CLIENT_DATA_DIR: &str = r"Riot Games\Riot Client\Data";
/// The `Data` folder of the LoL client, below `%LOCALAPPDATA%`.
pub const LOL_DATA_DIR: &str = r"Riot Games\League of Legends\Data";
/// The lockfile of Riot Client, below `%LOCALAPPDATA%`.
pub const LOCKFILE_PATH: &str = r"Riot Games\Riot Client\Config\lockfile";
/// The maximum time of one call of the local API.
pub const API_TIMEOUT: Duration = Duration::from_secs(5);
/// The maximum size of the body of an answer of the local API, in bytes.
pub const API_MAX_BODY: usize = 64 * 1024;
/// The maximum size of the lockfile, in bytes.
pub const LOCKFILE_MAX_LEN: usize = 4 * 1024;
/// The maximum number of entries that the file list reads.
pub const LIST_MAX_ENTRIES: usize = 4096;
/// The maximum depth of the folders that the file list enters.
pub const LIST_MAX_DEPTH: usize = 16;
/// The only host of the local API.
pub const API_HOST: &str = "127.0.0.1";
/// The user name of the basic authentication of the local API.
pub const API_USER: &str = "riot";
/// The path of the sign-in state.
pub const API_PATH_SESSION: &str = "/rso-auth/v1/session";
/// The path of the user information.
pub const API_PATH_USERINFO: &str = "/riot-client-auth/v1/userinfo";
/// The path of the authorization. It is the fallback for the identifier.
pub const API_PATH_AUTHORIZATION: &str = "/rso-auth/v1/authorization";
/// The path of the clean close.
pub const API_PATH_QUIT: &str = "/process-control/v1/process/quit";
/// The name of the environment variable for the program data folder.
pub const PROGRAM_DATA_VAR: &str = "PROGRAMDATA";
/// The install list of Riot, below `%PROGRAMDATA%`.
pub const INSTALLS_PATH: &str = r"Riot Games\RiotClientInstalls.json";
/// The maximum size of the install list, in bytes.
pub const INSTALLS_MAX_LEN: u64 = 256 * 1024;
/// The name of the install folder of League of Legends. It is the last part
/// of a key of `associated_client`. The comparison ignores the case.
pub const LOL_INSTALL_FOLDER_NAME: &str = "League of Legends";
/// The name of the lockfile in the install folder of League of Legends.
pub const LOL_LOCKFILE_NAME: &str = "lockfile";
/// The file name of Riot Client. The start refuses each other name.
pub const CLIENT_EXE_NAME: &str = "RiotClientServices.exe";
/// The path of the phase of the LoL client.
pub const API_PATH_GAMEFLOW_PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
/// The maximum length of a phase name, in characters.
pub const PHASE_MAX_LEN: usize = 64;
/// A temporary file of the writer starts with this text.
pub const TEMP_FILE_PREFIX: &str = "bladesurge-write-";
/// A temporary file of the writer ends with this text.
pub const TEMP_FILE_SUFFIX: &str = ".tmp";
/// The maximum length of one part of a path that the writer makes.
pub const PATH_PART_MAX_LEN: usize = 200;
/// The time between two lines about the wait for a game.
pub const WAIT_REPORT_INTERVAL: Duration = Duration::from_secs(15);
/// The folder of the product data of Riot, below `%PROGRAMDATA%`.
pub const METADATA_PATH: &str = r"Riot Games\Metadata";
/// The name of the product data of League of Legends.
pub const LOL_METADATA_NAME: &str = "league_of_legends.live";
/// The name of the product data of VALORANT.
pub const VALORANT_METADATA_NAME: &str = "valorant.live";
/// The size of the picture that the app takes from a game icon file.
pub const GAME_ICON_SIZE: u8 = 64;
/// The maximum size of a game icon file, in bytes.
pub const GAME_ICON_MAX_LEN: u64 = 4 * 1024 * 1024;
/// The sign-in options of Windows.
pub const SIGN_IN_SETTINGS_URL: &str = "ms-settings:signinoptions";

/// The first Windows 11 build and the system keys for the setup checks.
pub const FIRST_WINDOWS_11_BUILD: u32 = 22000;
pub const WINDOWS_VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
pub const SYSTEM_ENVIRONMENT_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
pub const LOL_CLIENT: &str = "LeagueClient.exe";
pub const VALORANT_CLIENT: &str = "VALORANT.exe";
pub const VALORANT_FOLDER: &str = "VALORANT";
pub const VALORANT_CHANNEL: &str = "live";
