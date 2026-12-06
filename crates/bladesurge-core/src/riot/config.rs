//! The data of the Riot Client logic.
//!
//! Each name, limit and time is data. The app can change a value in
//! [`RiotConfig`] without a change of the logic.

use std::time::Duration;

/// The client processes. Riot Client closes these. Compare without case.
pub const DEFAULT_CLIENT_PROCESSES: &[&str] = &[
    "RiotClientServices.exe",
    "Riot Client.exe",
    "RiotClientUx.exe",
    "RiotClientUxRender.exe",
    "LeagueClient.exe",
    "LeagueClientUx.exe",
    "LeagueClientUxRender.exe",
    "RiotClientCrashHandler.exe",
    "LeagueCrashHandler64.exe",
];

/// The game processes. A match can be in progress while one of them runs.
pub const DEFAULT_GAME_PROCESSES: &[&str] =
    &["League of Legends.exe", "VALORANT-Win64-Shipping.exe"];

/// The processes of the LoL client. A save refuses while one of them runs.
pub const DEFAULT_LOL_CLIENT_PROCESSES: &[&str] = &[
    "LeagueClient.exe",
    "LeagueClientUx.exe",
    "LeagueClientUxRender.exe",
];

/// The name of the session file.
pub const DEFAULT_SESSION_FILE_NAME: &str = "RiotGamesPrivateSettings.yaml";

/// The settings of the save logic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiotConfig {
    /// The names of the client processes.
    pub client_processes: Vec<String>,
    /// The names of the game processes.
    pub game_processes: Vec<String>,
    /// The names of the LoL client processes.
    pub lol_client_processes: Vec<String>,
    /// The file name of the session file.
    pub session_file_name: String,
    /// The maximum time to wait for the client processes to stop.
    pub exit_wait: Duration,
    /// The time between two looks at the process list.
    pub poll_interval: Duration,
    /// The number of new tries to read a file that is locked.
    pub read_retries: u32,
    /// The pause between two tries to read a locked file.
    pub retry_pause: Duration,
    /// The maximum number of files in one save.
    pub max_files: usize,
    /// The maximum size of all files in one save, in bytes.
    pub max_total_bytes: usize,
    /// The minimum length of an account name, in characters.
    pub name_min_len: usize,
    /// The maximum length of an account name, in characters.
    pub name_max_len: usize,
}

impl Default for RiotConfig {
    fn default() -> Self {
        fn owned(names: &[&str]) -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        }
        Self {
            client_processes: owned(DEFAULT_CLIENT_PROCESSES),
            game_processes: owned(DEFAULT_GAME_PROCESSES),
            lol_client_processes: owned(DEFAULT_LOL_CLIENT_PROCESSES),
            session_file_name: DEFAULT_SESSION_FILE_NAME.to_owned(),
            exit_wait: Duration::from_secs(15),
            poll_interval: Duration::from_millis(250),
            read_retries: 5,
            retry_pause: Duration::from_millis(200),
            max_files: 256,
            max_total_bytes: 16 * 1024 * 1024,
            name_min_len: 1,
            name_max_len: 64,
        }
    }
}
