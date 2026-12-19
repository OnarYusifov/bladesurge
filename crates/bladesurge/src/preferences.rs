//! The app saves only the setup flag and the five choices here.
//! Keep all account data in the vault.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{APP_DATA_DIR_NAME, PREFERENCES_FILE, PREFERENCES_LIMIT};

const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    version: u32,
    pub setup_complete: bool,
    pub startup: bool,
    pub auto_capture: bool,
    pub protect_lol: bool,
    pub automatic_updates: bool,
    pub send_reports: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: VERSION,
            setup_complete: false,
            startup: false,
            auto_capture: false,
            protect_lol: false,
            automatic_updates: true,
            send_reports: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    Read,
    Write,
}

/// Keep a copy of the last file. Refuse a write if the file changed on disk.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    previous: Option<Vec<u8>>,
    pub values: Preferences,
    pub restored: bool,
    pub existing_vault: bool,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Error::Read),
    };
    let mut bytes = Vec::new();
    file.take(PREFERENCES_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Read)?;
    // An unknown format can exceed this version's limit. Leave it intact.
    if bytes.len() as u64 > PREFERENCES_LIMIT {
        return Err(Error::Unsupported);
    }
    Ok(Some(bytes))
}

impl Store {
    pub fn load(local: &Path, has_vault: bool) -> Result<Self, Error> {
        let path = local.join(APP_DATA_DIR_NAME).join(PREFERENCES_FILE);
        let previous = read(&path)?;
        let defaults = Preferences {
            setup_complete: has_vault,
            ..Preferences::default()
        };
        let mut store = Store {
            path,
            previous,
            values: defaults,
            restored: false,
            existing_vault: has_vault,
        };
        if let Some(bytes) = &store.previous {
            // Check the version before the fields. Version 1 is the first format.
            #[derive(Deserialize)]
            struct Header {
                version: u64,
            }
            if let Ok(header) = serde_json::from_slice::<Header>(bytes)
                && header.version != u64::from(VERSION)
            {
                return Err(Error::Unsupported);
            }
            if let Ok(mut values) = serde_json::from_slice::<Preferences>(bytes) {
                store.existing_vault = has_vault && !values.setup_complete;
                if store.existing_vault {
                    values.setup_complete = true;
                    store.save(values)?;
                }
                store.values = values;
                return Ok(store);
            }
            // Keep the original in place until the replacement is ready.
            let backup = store.path.with_extension(format!(
                "damaged-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            fs::hard_link(&store.path, backup).map_err(|_| Error::Write)?;
            store.restored = true;
        }
        // A previous installation can have a vault without preferences.
        if has_vault || store.restored {
            store.save(defaults)?;
        }
        Ok(store)
    }

    pub fn save(&mut self, values: Preferences) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(&values).map_err(|_| Error::Write)?;
        let parent = self.path.parent().ok_or(Error::Write)?;
        fs::create_dir_all(parent).map_err(|_| Error::Write)?;
        let temp = self.path.with_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut file = File::create_new(&temp).map_err(|_| Error::Write)?;
        let result = (|| {
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|_| Error::Write)?;
            drop(file);
            if read(&self.path)? != self.previous {
                return Err(Error::Read);
            }
            fs::rename(&temp, &self.path).map_err(|_| Error::Write)
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        self.previous = Some(bytes);
        self.values = values;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-preferences-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            fs::create_dir(dir.join(APP_DATA_DIR_NAME)).unwrap();
            Self(dir)
        }
        fn path(&self) -> PathBuf {
            self.0.join(APP_DATA_DIR_NAME).join(PREFERENCES_FILE)
        }
        fn load(&self) -> Result<Store, Error> {
            Store::load(&self.0, false)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_updates_start_on() {
        let dir = Folder::new();
        let store = dir.load().unwrap();
        assert!(!dir.path().exists());
        assert_eq!(
            serde_json::to_value(store.values).unwrap(),
            serde_json::json!({
                "version":1,"setup_complete":false,"startup":false,"auto_capture":false,
                "protect_lol":false,"automatic_updates":true,"send_reports":false
            })
        );
    }

    #[test]
    fn an_existing_vault_needs_no_second_setup() {
        let dir = Folder::new();
        Store::load(&dir.0, true).unwrap();
        assert!(dir.load().unwrap().values.setup_complete);
    }

    #[test]
    fn importing_a_vault_keeps_the_saved_choices() {
        let dir = Folder::new();
        let mut store = dir.load().unwrap();
        let mut values = store.values;
        values.automatic_updates = false;
        store.save(values).unwrap();
        assert!(Store::load(&dir.0, true).unwrap().existing_vault);
        let restarted = Store::load(&dir.0, true).unwrap();
        assert!(!restarted.existing_vault);
        assert!(restarted.values.setup_complete);
        assert!(!restarted.values.automatic_updates);
    }

    #[test]
    fn all_choices_survive_a_restart() {
        let dir = Folder::new();
        let mut store = dir.load().unwrap();
        store.save(store.values).unwrap();
        let changed = Preferences {
            setup_complete: true,
            startup: true,
            auto_capture: true,
            protect_lol: true,
            automatic_updates: false,
            send_reports: true,
            ..store.values
        };
        store.save(changed).unwrap();
        assert_eq!(dir.load().unwrap().values, changed);
    }

    #[test]
    fn damage_restores_defaults_and_keeps_the_original() {
        for bytes in [
            b"{".as_slice(),
            br#"{"version":1,"startup":1}"#,
            br#"{"version":1}"#,
        ] {
            let dir = Folder::new();
            fs::write(dir.path(), bytes).unwrap();
            let store = dir.load().unwrap();
            assert!(store.restored);
            assert_eq!(store.values, Preferences::default());
            assert!(!dir.load().unwrap().restored);
            assert!(
                dir.path()
                    .parent()
                    .unwrap()
                    .read_dir()
                    .unwrap()
                    .any(|entry| fs::read(entry.unwrap().path()).unwrap() == bytes)
            );
        }
    }

    #[test]
    fn unknown_and_large_files_stay_intact() {
        for bytes in [
            br#"{"version":0}"#.to_vec(),
            br#"{"version":2,"extra":true}"#.to_vec(),
            vec![0; PREFERENCES_LIMIT as usize + 1],
        ] {
            let dir = Folder::new();
            fs::write(dir.path(), &bytes).unwrap();
            assert_eq!(dir.load().unwrap_err(), Error::Unsupported);
            assert_eq!(fs::read(dir.path()).unwrap(), bytes);
        }
    }

    #[test]
    fn a_failed_write_keeps_both_previous_values() {
        let dir = Folder::new();
        let mut store = dir.load().unwrap();
        let original = store.values;
        store.save(original).unwrap();
        fs::write(
            dir.path()
                .with_extension(format!("{}.tmp", std::process::id())),
            b"{",
        )
        .unwrap();
        // An interrupted write leaves a sibling file. A restart ignores it.
        assert_eq!(dir.load().unwrap().values, original);
        use std::os::windows::fs::OpenOptionsExt;
        // Allow reads, but prevent replacement.
        let _lock = File::options()
            .read(true)
            .share_mode(1)
            .open(dir.path())
            .unwrap();
        assert_eq!(
            store.save(Preferences {
                startup: true,
                ..original
            }),
            Err(Error::Write)
        );
        assert_eq!(store.values, original);
        assert_eq!(dir.load().unwrap().values, original);
    }

    #[test]
    fn a_new_file_blocks_an_old_writer() {
        let dir = Folder::new();
        let mut store = dir.load().unwrap();
        let future = br#"{"version":2}"#;
        fs::write(dir.path(), future).unwrap();
        assert_eq!(store.save(store.values), Err(Error::Read));
        assert_eq!(fs::read(dir.path()).unwrap(), future);
    }
}
