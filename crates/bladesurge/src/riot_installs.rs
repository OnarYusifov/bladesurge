//! The install list of Riot: `%PROGRAMDATA%\Riot Games\RiotClientInstalls.json`.
//!
//! The app reads two things from the list:
//!
//! - The path of Riot Client: the first path that exists of `rc_live` and
//!   `rc_default`. Its file name must be `RiotClientServices.exe`.
//! - The install folder of League of Legends: the keys of `associated_client`
//!   are the install folders of the products. The key whose last part is
//!   `League of Legends` is the folder of the LoL client. The lockfile of the
//!   LoL client is in this folder.
//!
//! The app does not prove more than this. It does not read another key. An
//! error holds no path and no content of the file.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use bladesurge_core::riot::files::FileErrorKind;
use serde::Deserialize;

use crate::config;
use crate::riot_files::{from_io, plain_metadata};

/// The reasons why the install list gives no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallsError {
    /// The file does not exist.
    Missing,
    /// The file cannot be read, or it is too large, or it is a link.
    Unreadable,
    /// The file is not the JSON that the app expects.
    Damaged,
    /// No key of the path of Riot Client gives a file that exists.
    NoClient,
    /// The file that exists has a wrong name. The app does not start it.
    WrongClientName,
    /// The list has no install folder of League of Legends.
    NoLolFolder,
}

/// The content of the install list. Only the keys that the app uses.
#[derive(Debug, Deserialize)]
pub struct Installs {
    rc_live: Option<String>,
    rc_default: Option<String>,
    associated_client: Option<BTreeMap<String, serde_json::Value>>,
}

/// Read the install list from the bytes of the file.
pub fn parse_installs(bytes: &[u8]) -> Result<Installs, InstallsError> {
    // A list or a text is not the object that the app expects.
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(InstallsError::Damaged);
    }
    serde_json::from_slice(bytes).map_err(|_| InstallsError::Damaged)
}

/// Read the install list from a file.
pub fn read_installs(path: &Path) -> Result<Installs, InstallsError> {
    let metadata = plain_metadata(path).map_err(|error| match error.kind {
        FileErrorKind::Missing => InstallsError::Missing,
        _ => InstallsError::Unreadable,
    })?;
    if !metadata.is_file() || metadata.len() > config::INSTALLS_MAX_LEN {
        return Err(InstallsError::Unreadable);
    }
    let file = File::open(path).map_err(|error| match from_io(&error).kind {
        FileErrorKind::Missing => InstallsError::Missing,
        _ => InstallsError::Unreadable,
    })?;
    let mut bytes = Vec::new();
    file.take(config::INSTALLS_MAX_LEN + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| InstallsError::Unreadable)?;
    if bytes.len() as u64 > config::INSTALLS_MAX_LEN {
        return Err(InstallsError::Unreadable);
    }
    parse_installs(&bytes)
}

/// The path of the install list below the program data folder.
pub fn installs_path(program_data: &Path) -> PathBuf {
    program_data.join(config::INSTALLS_PATH)
}

/// Compare a file name with the name that the app expects, without case.
fn has_name(path: &Path, expected: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(expected))
}

impl Installs {
    /// The path of Riot Client: the first of `rc_live` and `rc_default` that
    /// is an absolute path to a file that exists. Its file name must be
    /// `expected_name`.
    pub fn client_path(&self, expected_name: &str) -> Result<PathBuf, InstallsError> {
        let found = [&self.rc_live, &self.rc_default]
            .into_iter()
            .flatten()
            .map(PathBuf::from)
            .find(|path| path.is_absolute() && path.is_file())
            .ok_or(InstallsError::NoClient)?;
        if has_name(&found, expected_name) {
            Ok(found)
        } else {
            Err(InstallsError::WrongClientName)
        }
    }

    /// Check only the installation roots that Riot Client lists. An old
    /// directory or a missing icon does not tell us if the game exists.
    pub fn games(&self) -> crate::setup::Games {
        let mut games = crate::setup::Games::default();
        for key in self.associated_client.iter().flat_map(BTreeMap::keys) {
            let path = Path::new(key);
            if !path.is_absolute() {
                continue;
            }
            if has_name(path, config::LOL_INSTALL_FOLDER_NAME) {
                games.lol |= path.join(config::LOL_CLIENT).is_file();
            } else if has_name(path, config::VALORANT_FOLDER) {
                games.valorant |= path
                    .join(config::VALORANT_CHANNEL)
                    .join(config::VALORANT_CLIENT)
                    .is_file();
            } else if has_name(path, config::VALORANT_CHANNEL)
                && path
                    .parent()
                    .is_some_and(|p| has_name(p, config::VALORANT_FOLDER))
            {
                games.valorant |= path.join(config::VALORANT_CLIENT).is_file();
            }
        }
        games
    }

    /// The install folders of League of Legends: each key of
    /// `associated_client` whose last part is `folder_name`, in the order of
    /// the keys. The list can hold an old folder that does not exist and the
    /// real one. The result holds only the absolute paths to folders that
    /// exist. It is an error if there is none.
    pub fn lol_folders(&self, folder_name: &str) -> Result<Vec<PathBuf>, InstallsError> {
        let folders: Vec<PathBuf> = self
            .associated_client
            .iter()
            .flat_map(BTreeMap::keys)
            .map(|key| PathBuf::from(key.trim_end_matches(['/', '\\'])))
            .filter(|path| path.is_absolute() && has_name(path, folder_name) && path.is_dir())
            .collect();
        if folders.is_empty() {
            Err(InstallsError::NoLolFolder)
        } else {
            Ok(folders)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-installs-test-{}-{number}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp folder");
            Self(dir)
        }

        fn put(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().expect("parent")).expect("folders");
            fs::write(&path, bytes).expect("write");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Make the JSON text of a list. The paths use forward slashes, as Riot
    /// does.
    fn json(rc_live: Option<&Path>, rc_default: Option<&Path>, keys: &[&Path]) -> String {
        fn quote(path: &Path) -> String {
            serde_json::to_string(&path.to_string_lossy().replace('\\', "/")).expect("json")
        }
        let mut parts = Vec::new();
        if let Some(path) = rc_live {
            parts.push(format!("\"rc_live\":{}", quote(path)));
        }
        if let Some(path) = rc_default {
            parts.push(format!("\"rc_default\":{}", quote(path)));
        }
        let keys: Vec<String> = keys
            .iter()
            .map(|key| format!("{}:{}", quote(key), quote(&key.join("x.exe"))))
            .collect();
        parts.push(format!("\"associated_client\":{{{}}}", keys.join(",")));
        parts.push("\"other\":[1,2]".to_owned());
        format!("{{{}}}", parts.join(","))
    }

    const NAME: &str = config::CLIENT_EXE_NAME;

    #[test]
    fn a_missing_file_gives_missing() {
        let dir = TempDir::new();
        assert_eq!(
            read_installs(&dir.0.join("none.json")).unwrap_err(),
            InstallsError::Missing
        );
    }

    #[test]
    fn a_damaged_file_gives_damaged() {
        let dir = TempDir::new();
        for (index, bytes) in [
            &b""[..],
            b"not json",
            b"[]",
            b"\"text\"",
            b"{\"rc_live\":",
            b"{\"rc_live\":5}",
            b"{\"associated_client\":[]}",
            &[0xff, 0xfe][..],
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.put(&format!("{index}.json"), bytes);
            assert_eq!(
                read_installs(&path).unwrap_err(),
                InstallsError::Damaged,
                "{index}"
            );
        }
    }

    #[test]
    fn a_large_file_and_a_folder_are_unreadable() {
        let dir = TempDir::new();
        let large = dir.put(
            "large.json",
            &vec![b' '; usize::try_from(config::INSTALLS_MAX_LEN).expect("len") + 1],
        );
        assert_eq!(
            read_installs(&large).unwrap_err(),
            InstallsError::Unreadable
        );
        fs::create_dir_all(dir.0.join("folder.json")).expect("folder");
        assert_eq!(
            read_installs(&dir.0.join("folder.json")).unwrap_err(),
            InstallsError::Unreadable
        );
    }

    #[test]
    fn a_list_without_the_keys_is_good_but_gives_no_answer() {
        let installs = parse_installs(b"{}").expect("parse");
        assert_eq!(installs.client_path(NAME), Err(InstallsError::NoClient));
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Err(InstallsError::NoLolFolder)
        );
    }

    #[test]
    fn rc_live_is_the_first_choice() {
        let dir = TempDir::new();
        let live = dir.put(&format!("live/{NAME}"), b"x");
        let default = dir.put(&format!("default/{NAME}"), b"x");
        let installs =
            parse_installs(json(Some(&live), Some(&default), &[]).as_bytes()).expect("parse");
        assert_eq!(installs.client_path(NAME).expect("path"), live);
    }

    #[test]
    fn rc_default_is_used_when_rc_live_does_not_exist() {
        let dir = TempDir::new();
        let missing = dir.0.join(format!("missing/{NAME}"));
        let default = dir.put(&format!("default/{NAME}"), b"x");
        let installs =
            parse_installs(json(Some(&missing), Some(&default), &[]).as_bytes()).expect("parse");
        assert_eq!(installs.client_path(NAME).expect("path"), default);
        let installs = parse_installs(json(None, Some(&default), &[]).as_bytes()).expect("parse");
        assert_eq!(installs.client_path(NAME).expect("path"), default);
    }

    #[test]
    fn a_path_that_does_not_exist_gives_no_client() {
        let dir = TempDir::new();
        let missing = dir.0.join(format!("missing/{NAME}"));
        let installs =
            parse_installs(json(Some(&missing), Some(&missing), &[]).as_bytes()).expect("parse");
        assert_eq!(installs.client_path(NAME), Err(InstallsError::NoClient));
        // A folder is not a file.
        let folder = dir.0.join("folder");
        fs::create_dir_all(&folder).expect("folder");
        let installs = parse_installs(json(Some(&folder), None, &[]).as_bytes()).expect("parse");
        assert_eq!(installs.client_path(NAME), Err(InstallsError::NoClient));
    }

    #[test]
    fn a_relative_path_is_refused() {
        let installs = parse_installs(br#"{"rc_live":"Cargo.toml","rc_default":"."}"#).expect("p");
        assert_eq!(
            installs.client_path("Cargo.toml"),
            Err(InstallsError::NoClient)
        );
    }

    #[test]
    fn a_wrong_file_name_is_refused() {
        let dir = TempDir::new();
        let other = dir.put("live/Other.exe", b"x");
        let installs = parse_installs(json(Some(&other), None, &[]).as_bytes()).expect("parse");
        assert_eq!(
            installs.client_path(NAME),
            Err(InstallsError::WrongClientName)
        );
        // The first path that exists decides. A later good path does not
        // help.
        let good = dir.put(&format!("default/{NAME}"), b"x");
        let installs =
            parse_installs(json(Some(&other), Some(&good), &[]).as_bytes()).expect("parse");
        assert_eq!(
            installs.client_path(NAME),
            Err(InstallsError::WrongClientName)
        );
    }

    #[test]
    fn the_name_comparison_ignores_the_case() {
        let dir = TempDir::new();
        let path = dir.put("live/riotclientservices.EXE", b"x");
        let installs = parse_installs(json(Some(&path), None, &[]).as_bytes()).expect("parse");
        assert!(installs.client_path(NAME).is_ok());
    }

    #[test]
    fn only_a_game_with_a_client_in_the_install_list_is_available() {
        let dir = TempDir::new();
        let lol = dir.0.join(config::LOL_INSTALL_FOLDER_NAME);
        let val = dir.0.join(config::VALORANT_FOLDER);
        let live = val.join(config::VALORANT_CHANNEL);
        fs::create_dir_all(&lol).unwrap();
        fs::create_dir_all(&live).unwrap();
        let installs = parse_installs(json(None, None, &[&lol, &live]).as_bytes()).unwrap();
        assert_eq!(installs.games(), crate::setup::Games::default());
        fs::write(live.join(config::VALORANT_CLIENT), []).unwrap();
        assert!(installs.games().valorant);
        assert!(!installs.games().lol);
        fs::write(lol.join(config::LOL_CLIENT), []).unwrap();
        let roots = parse_installs(json(None, None, &[&lol, &val]).as_bytes()).unwrap();
        assert_eq!(roots.games(), crate::setup::Games::BOTH);
    }

    #[test]
    fn the_lol_folder_is_the_key_with_the_right_last_part() {
        let dir = TempDir::new();
        let valorant = dir.0.join("VALORANT");
        let lol = dir.0.join("League of Legends");
        let pbe = dir.0.join("League of Legends (PBE)");
        for folder in [&valorant, &lol, &pbe] {
            fs::create_dir_all(folder).expect("folder");
        }
        let installs =
            parse_installs(json(None, None, &[&valorant, &pbe, &lol]).as_bytes()).expect("parse");
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Ok(vec![lol])
        );
    }

    #[test]
    fn more_than_one_folder_gives_each_one_that_exists() {
        // An old folder that does not exist, and the real one (the list of
        // the PC has such a pair).
        let dir = TempDir::new();
        let old = dir.0.join("old").join("League of Legends");
        let real = dir.0.join("real").join("League of Legends");
        let second = dir.0.join("second").join("League of Legends");
        fs::create_dir_all(&real).expect("folder");
        fs::create_dir_all(&second).expect("folder");
        let installs =
            parse_installs(json(None, None, &[&old, &real, &second]).as_bytes()).expect("parse");
        // The keys come in sorted order: old, real, second.
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Ok(vec![real, second])
        );
    }

    #[test]
    fn a_key_with_a_slash_at_the_end_and_another_case_is_good() {
        let dir = TempDir::new();
        let lol = dir.0.join("league of legends");
        fs::create_dir_all(&lol).expect("folder");
        let text = format!(
            r#"{{"associated_client":{{"{}/":"x"}}}}"#,
            lol.to_string_lossy().replace('\\', "/")
        );
        let installs = parse_installs(text.as_bytes()).expect("parse");
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Ok(vec![lol])
        );
    }

    #[test]
    fn a_key_for_a_folder_that_does_not_exist_gives_no_lol_folder() {
        let dir = TempDir::new();
        let lol = dir.0.join("League of Legends");
        let installs = parse_installs(json(None, None, &[&lol]).as_bytes()).expect("parse");
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Err(InstallsError::NoLolFolder)
        );
    }

    #[test]
    fn a_list_without_the_lol_key_gives_no_lol_folder() {
        let dir = TempDir::new();
        let valorant = dir.0.join("VALORANT");
        fs::create_dir_all(&valorant).expect("folder");
        let installs = parse_installs(json(None, None, &[&valorant]).as_bytes()).expect("parse");
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Err(InstallsError::NoLolFolder)
        );
        // A relative key is refused.
        let installs =
            parse_installs(br#"{"associated_client":{"League of Legends":"x"}}"#).expect("parse");
        assert_eq!(
            installs.lol_folders(config::LOL_INSTALL_FOLDER_NAME),
            Err(InstallsError::NoLolFolder)
        );
    }

    #[test]
    fn the_path_of_the_list_comes_from_the_config() {
        assert!(installs_path(Path::new("C:\\synthetic")).ends_with(config::INSTALLS_PATH));
    }
}
