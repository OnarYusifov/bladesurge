//! First start. Check availability without opening a credential or a session.
use std::path::PathBuf;

use crate::processes::ToolhelpProcesses;
use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::Game;
use bladesurge_core::riot::process::{ProcessSource, running_games};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::HSTRING;

use crate::preferences::{Error, Store};
use crate::{config, hello, riot_installs, vault_file};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Games {
    pub lol: bool,
    pub valorant: bool,
}

impl Games {
    pub const BOTH: Self = Self {
        lol: true,
        valorant: true,
    };
    pub fn available(self, game: Game) -> bool {
        match game {
            Game::Lol => self.lol,
            Game::Valorant => self.valorant,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Checking,
    Windows,
    Hello,
    Client,
    Game,
    Ready,
    Privacy,
    Options,
    Saving,
    SaveFailed,
    Complete,
    Existing,
    Settings,
    Restored,
    LoadFailed(Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checks {
    pub windows: bool,
    pub hello: bool,
    pub client: bool,
    pub games: Games,
}

impl Checks {
    pub fn page(self) -> Page {
        if !self.windows {
            Page::Windows
        } else if !self.hello {
            Page::Hello
        } else if !self.client {
            Page::Client
        } else if !self.games.lol && !self.games.valorant {
            Page::Game
        } else {
            Page::Ready
        }
    }
}

/// Tell if an automatic popup can open: no game runs, and the list of the processes
/// can be read.
pub fn can_open() -> bool {
    ToolhelpProcesses
        .list()
        .is_ok_and(|list| running_games(&list, &RiotConfig::default()).is_empty())
}

fn system_value(key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 64];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: The buffer is writable for size bytes. Both strings live for the call.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let end = buffer.iter().position(|c| *c == 0)?;
    String::from_utf16(&buffer[..end]).ok()
}

fn supported_windows() -> bool {
    // An x64 app can also run under emulation on ARM. Check the host.
    system_value(config::SYSTEM_ENVIRONMENT_KEY, "PROCESSOR_ARCHITECTURE").as_deref()
        == Some("AMD64")
        && system_value(config::WINDOWS_VERSION_KEY, "InstallationType").as_deref()
            == Some("Client")
        && system_value(config::WINDOWS_VERSION_KEY, "CurrentBuildNumber")
            .and_then(|s| s.parse::<u32>().ok())
            .is_some_and(|build| build >= config::FIRST_WINDOWS_11_BUILD)
}

pub fn installation() -> (bool, Games) {
    let installs = std::env::var_os(config::PROGRAM_DATA_VAR)
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .and_then(|root| riot_installs::read_installs(&riot_installs::installs_path(&root)).ok());
    match installs {
        Some(install) => (
            install.client_path(config::CLIENT_EXE_NAME).is_ok(),
            install.games(),
        ),
        None => (false, Games::default()),
    }
}

pub fn load() -> Result<(Store, Checks), Error> {
    let local = std::env::var_os(config::LOCAL_APP_DATA_VAR)
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .ok_or(Error::Read)?;
    let has_vault = vault_file::default_vault_path(&local)
        .try_exists()
        .map_err(|_| Error::Read)?;
    let store = Store::load(&local, has_vault)?;
    let (client, games) = installation();
    let checks = Checks {
        windows: supported_windows(),
        hello: hello::ensure_supported().is_ok(),
        client,
        games,
    };
    Ok((store, checks))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_requirement_blocks_setup_and_either_game_is_enough() {
        let mut checks = Checks {
            windows: false,
            hello: false,
            client: false,
            games: Games::default(),
        };
        assert_eq!(checks.page(), Page::Windows);
        checks.windows = true;
        assert_eq!(checks.page(), Page::Hello);
        checks.hello = true;
        assert_eq!(checks.page(), Page::Client);
        checks.client = true;
        assert_eq!(checks.page(), Page::Game);
        checks.games.lol = true;
        assert_eq!(checks.page(), Page::Ready);
        checks.games = Games {
            lol: false,
            valorant: true,
        };
        assert_eq!(checks.page(), Page::Ready);
    }
}
