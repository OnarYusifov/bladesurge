//! The local API of the LoL client: the phase of the game flow.
//!
//! [`LolGameflow`] finds the install folder of League of Legends in the
//! install list (see [`crate::riot_installs`]), reads the lockfile of the
//! LoL client in that folder, makes sure that the process of the lockfile
//! runs, and asks `GET /lol-gameflow/v1/gameflow-phase`. The call uses the
//! HTTP code of [`crate::riot_api`]: the host is `127.0.0.1`, the user is
//! `riot` and the password is the one of the lockfile.
//!
//! Each failure is a [`PhaseError`]. The core then asks Onar. The error holds
//! no reason, so no path, no password and no answer can come out of it.

use std::path::PathBuf;

use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::lockfile::{LockfilePassword, LockfileSource, parse_lockfile};
use bladesurge_core::riot::process::{ProcessInfo, ProcessSource, name_in_list};
use bladesurge_core::riot::prompts::{LolClientApi, PhaseError};

use crate::config;
use crate::processes::ToolhelpProcesses;
use crate::riot_api::fetch_gameflow_phase;
use crate::riot_files::RiotLockfile;
use crate::riot_installs::{installs_path, read_installs};

/// The phase of the LoL client, from its local API.
pub struct LolGameflow {
    installs_path: PathBuf,
    config: RiotConfig,
}

impl LolGameflow {
    /// Make a client. It reads nothing.
    pub fn new(installs_path: PathBuf, config: RiotConfig) -> Self {
        Self {
            installs_path,
            config,
        }
    }

    /// Make a client for `%PROGRAMDATA%`.
    pub fn from_program_data(program_data: &std::path::Path, config: RiotConfig) -> Self {
        Self::new(installs_path(program_data), config)
    }
}

/// Read the phase from the texts of the lockfiles of the LoL client. The
/// install list can name more than one folder. The function takes the first
/// lockfile that is good and whose process runs with the name of a LoL client
/// process, and calls `fetch` with its port and password. It does not try
/// another folder after that. A damaged lockfile or a lockfile of a process
/// that does not run is skipped.
pub fn phase_from_lockfiles<'a>(
    lockfile_texts: impl IntoIterator<Item = &'a str>,
    processes: &[ProcessInfo],
    config: &RiotConfig,
    mut fetch: impl FnMut(u16, &LockfilePassword) -> Result<String, PhaseError>,
) -> Result<String, PhaseError> {
    for text in lockfile_texts {
        let Ok(lock) = parse_lockfile(text) else {
            continue;
        };
        let runs = processes.iter().any(|process| {
            process.pid == lock.pid && name_in_list(&process.name, &config.lol_client_processes)
        });
        if runs {
            return fetch(lock.port, &lock.password);
        }
    }
    Err(PhaseError)
}

impl LolClientApi for LolGameflow {
    fn gameflow_phase(&self) -> Result<String, PhaseError> {
        let installs = read_installs(&self.installs_path).map_err(|_| PhaseError)?;
        let folders = installs
            .lol_folders(config::LOL_INSTALL_FOLDER_NAME)
            .map_err(|_| PhaseError)?;
        // A folder without a lockfile, or with one that cannot be read, is
        // skipped. The texts erase themselves.
        let texts: Vec<_> = folders
            .iter()
            .filter_map(|folder| {
                RiotLockfile::new(folder.join(config::LOL_LOCKFILE_NAME))
                    .read()
                    .ok()
                    .flatten()
            })
            .collect();
        let processes = ToolhelpProcesses.list().map_err(|_| PhaseError)?;
        phase_from_lockfiles(
            texts.iter().map(|text| text.as_str()),
            &processes,
            &self.config,
            fetch_gameflow_phase,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    const LOCK: &str = "LeagueClient:4242:50001:synthetic-password:https";

    fn process(pid: u32, name: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_live_lockfile_gives_the_port_and_the_password_to_the_call() {
        let config = RiotConfig::default();
        let list = [process(1, "x.exe"), process(4242, "leagueclient.EXE")];
        let result = phase_from_lockfiles([LOCK], &list, &config, |port, password| {
            assert_eq!(port, 50001);
            assert_eq!(password.expose(), "synthetic-password");
            Ok("ChampSelect".to_owned())
        });
        assert_eq!(result, Ok("ChampSelect".to_owned()));
    }

    #[test]
    fn a_call_error_is_the_result() {
        let config = RiotConfig::default();
        let list = [process(4242, "LeagueClient.exe")];
        let result = phase_from_lockfiles([LOCK], &list, &config, |_, _| Err(PhaseError));
        assert_eq!(result, Err(PhaseError));
    }

    #[test]
    fn no_call_goes_out_when_the_process_does_not_run() {
        let config = RiotConfig::default();
        let called = Cell::new(false);
        let cases: [Vec<ProcessInfo>; 4] = [
            vec![],
            // Another pid.
            vec![process(1, "LeagueClient.exe")],
            // The pid of a process with a wrong name (the pid was used again).
            vec![process(4242, "notepad.exe")],
            // A client process that is not a LoL client process.
            vec![process(4242, "RiotClientServices.exe")],
        ];
        for list in cases {
            let result = phase_from_lockfiles([LOCK], &list, &config, |_, _| {
                called.set(true);
                Ok("Lobby".to_owned())
            });
            assert_eq!(result, Err(PhaseError));
        }
        assert!(!called.get());
    }

    #[test]
    fn no_call_goes_out_for_a_damaged_lockfile() {
        let config = RiotConfig::default();
        let list = [process(4242, "LeagueClient.exe")];
        let called = Cell::new(false);
        for text in [
            "",
            "LeagueClient:4242:50001:synthetic-password",
            "LeagueClient:4242:50001:synthetic-password:http",
            "LeagueClient:x:50001:synthetic-password:https",
            "LeagueClient:4242:0:synthetic-password:https",
        ] {
            let result = phase_from_lockfiles([text], &list, &config, |_, _| {
                called.set(true);
                Ok("Lobby".to_owned())
            });
            assert_eq!(result, Err(PhaseError), "{text:?}");
        }
        assert!(!called.get());
    }

    #[test]
    fn the_first_live_lockfile_of_more_than_one_folder_is_used() {
        let config = RiotConfig::default();
        let stale = "LeagueClient:100:50100:stale-password:https";
        let live = "LeagueClient:4242:50001:synthetic-password:https";
        let other = "LeagueClient:4243:50002:other-password:https";
        let list = [
            process(4242, "LeagueClient.exe"),
            process(4243, "LeagueClient.exe"),
        ];
        // The old folder has a lockfile of a process that does not run.
        let mut ports = Vec::new();
        let result = phase_from_lockfiles([stale, live, other], &list, &config, |port, _| {
            ports.push(port);
            Ok("Lobby".to_owned())
        });
        assert_eq!(result, Ok("Lobby".to_owned()));
        assert_eq!(ports, [50001], "one call, with the first live lockfile");
        // A damaged lockfile is skipped.
        let mut ports = Vec::new();
        let result = phase_from_lockfiles(["damaged", live], &list, &config, |port, _| {
            ports.push(port);
            Ok("Lobby".to_owned())
        });
        assert!(result.is_ok());
        assert_eq!(ports, [50001]);
        // The call of the first live lockfile decides. No second try.
        let mut calls = 0;
        let result = phase_from_lockfiles([live, other], &list, &config, |_, _| {
            calls += 1;
            Err(PhaseError)
        });
        assert_eq!(result, Err(PhaseError));
        assert_eq!(calls, 1);
        // No live lockfile at all.
        let result = phase_from_lockfiles([stale], &list, &config, |_, _| Ok("x".to_owned()));
        assert_eq!(result, Err(PhaseError));
    }

    #[test]
    fn an_old_folder_that_does_not_exist_does_not_hide_the_real_one() {
        // The install list names an old folder that does not exist, and the
        // real folder with a lockfile of a process that does not run.
        let dir = temp_dir();
        let old = dir.join("old").join("League of Legends");
        let real = dir.join("real").join("League of Legends");
        fs::create_dir_all(&real).expect("folder");
        fs::write(
            real.join(config::LOL_LOCKFILE_NAME),
            "LeagueClient:4294967295:50001:synthetic-password:https",
        )
        .expect("write");
        let list = dir.join("list.json");
        let key = |path: &std::path::Path| path.to_string_lossy().replace('\\', "/");
        fs::write(
            &list,
            serde_json::json!({ "associated_client": { key(&old): "x", key(&real): "x" } })
                .to_string(),
        )
        .expect("write");
        let api = LolGameflow::new(list, RiotConfig::default());
        // The real folder is found, its lockfile is read, and the process
        // check fails. The answer is an error, with no call to a port.
        assert_eq!(api.gameflow_phase(), Err(PhaseError));
        let _ = fs::remove_dir_all(dir);
    }

    fn temp_dir() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "bladesurge-lolapi-test-{}-{number}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp folder");
        dir
    }

    #[test]
    fn a_missing_list_gives_an_error() {
        let dir = temp_dir();
        let api = LolGameflow::new(dir.join("none.json"), RiotConfig::default());
        assert_eq!(api.gameflow_phase(), Err(PhaseError));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_list_without_the_lockfile_gives_an_error() {
        let dir = temp_dir();
        let lol = dir.join("League of Legends");
        fs::create_dir_all(&lol).expect("folder");
        let list = dir.join("list.json");
        fs::write(
            &list,
            serde_json::json!({
                "associated_client": { format!("{}/", lol.to_string_lossy().replace('\\', "/")): "x" }
            })
            .to_string(),
        )
        .expect("write");
        let api = LolGameflow::new(list, RiotConfig::default());
        // The folder has no lockfile.
        assert_eq!(api.gameflow_phase(), Err(PhaseError));
        // A lockfile of a process that does not run.
        fs::write(
            lol.join(config::LOL_LOCKFILE_NAME),
            "LeagueClient:4294967295:50001:synthetic-password:https",
        )
        .expect("write");
        assert_eq!(api.gameflow_phase(), Err(PhaseError));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_path_of_the_list_comes_from_the_config() {
        let api = LolGameflow::from_program_data(
            std::path::Path::new("C:\\synthetic"),
            RiotConfig::default(),
        );
        assert!(api.installs_path.ends_with(config::INSTALLS_PATH));
    }
}
