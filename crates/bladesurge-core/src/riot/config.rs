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

/// The processes of Vanguard. Bladesurge never stops them. The names have no
/// `.exe` and the comparison ignores the case. This list is a safety limit,
/// so it is not a field of [`RiotConfig`].
pub const VANGUARD_PROCESSES: &[&str] = &["vgc", "vgtray"];

/// The phases of the LoL client that need a question before a close.
pub const DEFAULT_QUESTION_PHASES: &[&str] = &[
    "ReadyCheck",
    "ChampSelect",
    "GameStart",
    "InProgress",
    "Reconnect",
    "CheckedIntoTournament",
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
    /// The number of new tries to write or remove a file that is locked.
    pub write_retries: u32,
    /// The maximum number of rounds of the forced stop.
    pub stop_rounds: u32,
    /// The time to wait for the processes to stop after one round of the
    /// forced stop.
    pub stop_wait: Duration,
    /// The phases of the LoL client that need a question. Compare without
    /// case.
    pub question_phases: Vec<String>,
    /// The maximum time to wait for a game to close.
    pub game_wait: Duration,
    /// The time between two looks at the game processes.
    pub game_poll_interval: Duration,
    /// The launch argument for the product League of Legends.
    pub launch_lol: String,
    /// The launch argument for the product VALORANT.
    pub launch_valorant: String,
    /// The launch argument for the patchline.
    pub launch_patchline: String,
    /// The maximum time to wait for the sign-in after the start.
    pub result_wait: Duration,
    /// The time between two looks at the sign-in state.
    pub result_poll_interval: Duration,
    /// The time that a sign-in prompt must stay before the app tells that the
    /// session is dead. Riot Client can show the prompt for a short time
    /// while it restores a session.
    pub dead_session_stable: Duration,
    /// The maximum time to wait while the user signs in by hand.
    pub manual_sign_in_wait: Duration,
    /// The time between two looks at the state while the user signs in.
    pub manual_sign_in_poll: Duration,
    /// The time that the app shows the notice about the restart of Riot
    /// Client, after a manual sign-in.
    pub restart_notice: Duration,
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
            write_retries: 5,
            stop_rounds: 4,
            stop_wait: Duration::from_secs(2),
            question_phases: owned(DEFAULT_QUESTION_PHASES),
            game_wait: Duration::from_secs(180),
            game_poll_interval: Duration::from_secs(1),
            launch_lol: "--launch-product=league_of_legends".to_owned(),
            launch_valorant: "--launch-product=valorant".to_owned(),
            launch_patchline: "--launch-patchline=live".to_owned(),
            result_wait: Duration::from_secs(45),
            result_poll_interval: Duration::from_millis(500),
            dead_session_stable: Duration::from_secs(5),
            manual_sign_in_wait: Duration::from_secs(600),
            manual_sign_in_poll: Duration::from_secs(2),
            restart_notice: Duration::from_secs(10),
            max_files: 256,
            max_total_bytes: 16 * 1024 * 1024,
            name_min_len: 1,
            name_max_len: 64,
        }
    }
}
